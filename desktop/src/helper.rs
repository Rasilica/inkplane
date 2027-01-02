//! Claude Code and Codex at work in the open document. They are the programs somebody installed
//! and signed in to, run as they were published: their login is neither read nor offered here.
//! Their own tools are turned off, and those of the editor reach them over a socket.

use std::{
    collections::HashMap,
    ffi::OsString,
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::Shutdown,
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    #[cfg(test)]
    Claude,
    Codex,
}

impl Kind {
    pub const ALL: [Self; 1] = [Self::Codex];

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            #[cfg(test)]
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }

    /// The oldest version whose options are known to keep its own tools away.
    fn least(self) -> [u32; 3] {
        match self {
            #[cfg(test)]
            Self::Claude => [2, 1, 100],
            Self::Codex => [0, 180, 0],
        }
    }

    fn status(self) -> [&'static str; 2] {
        match self {
            #[cfg(test)]
            Self::Claude => ["auth", "status"],
            Self::Codex => ["login", "status"],
        }
    }
}

/// What Codex can do besides talking and using the tools of the editor.
const CODEX_FEATURES: [&str; 14] = [
    "shell_tool",
    "unified_exec",
    "view_image",
    "multi_agent",
    "multi_agent_v2",
    "apps",
    "plugins",
    "image_generation",
    "browser_use",
    "computer_use",
    "in_app_browser",
    "hooks",
    "goals",
    "tool_suggest",
];
/// What the programs need of the environment. A key for an interface that is paid by use is left
/// out, so that they work with the subscription they are signed in to.
const KEPT: [&str; 7] = ["HOME", "USER", "LOGNAME", "SHELL", "TMPDIR", "LANG", "CODEX_HOME"];
/// Places that programs are installed to, should the shell not tell its own.
const PLACES: [&str; 6] = ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin", "/usr/sbin", "/sbin"];
const PATIENCE: Duration = Duration::from_secs(10);
/// Bytes of complaints that are kept.
const MOST_ERRORS: usize = 4096;

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

unsafe extern "C" {
    fn kill(process: i32, signal: i32) -> i32;
}
const TERMINATE: i32 = 15;
const KILL: i32 = 9;

/// End a program and everything it has started.
fn end(group: i32, signal: i32) {
    // SAFETY: no memory is shared. The group is that of a child that was started with its own.
    unsafe { kill(-group, signal) };
}

fn command(program: &Path, path: &OsString) -> Command {
    let mut command = Command::new(program);
    command.env_clear().env("PATH", path).process_group(0);
    command.envs(KEPT.iter().filter_map(|name| Some((name, std::env::var_os(name)?))));
    command
}

/// What a program says and whether it was content, if it ends in time.
fn answer(mut command: Command) -> Option<(bool, String)> {
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut out = child.stdout.take()?;
    let reader = thread::spawn(move || {
        let mut said = Vec::new();
        out.read_to_end(&mut said).map(|_| String::from_utf8_lossy(&said).into_owned()).unwrap_or_default()
    });
    let start = Instant::now();
    loop {
        match child.try_wait().ok()? {
            Some(status) => return Some((status.success(), reader.join().ok()?)),
            None if start.elapsed() > PATIENCE => {
                end(child.id() as i32, KILL);
                let _ = child.wait();
                return None;
            }
            None => thread::sleep(Duration::from_millis(20)),
        }
    }
}

/// Where programs are. Finder starts an app without what the shell of the person knows.
pub fn search_path() -> OsString {
    let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into());
    let plain = PLACES.join(":").into();
    let mut ask = command(Path::new(&shell), &plain);
    ask.args(["-i", "-l", "-c", "printf '\\001%s\\001' \"$PATH\""]);
    let told = answer(ask).and_then(|(_, said)| said.split('\u{1}').nth(1).map(str::to_owned));
    let home = std::env::var("HOME").unwrap_or_default();
    format!("{}:{home}/.local/bin:{}", told.unwrap_or_default(), PLACES.join(":")).into()
}

pub fn find(kind: Kind, path: &OsString) -> Option<PathBuf> {
    std::env::split_paths(path).filter(|folder| folder.is_absolute()).map(|folder| folder.join(kind.name())).find(|file| {
        fs::metadata(file).is_ok_and(|about| about.is_file() && about.permissions().mode() & 0o111 != 0)
    })
}

/// The first three numbers in what a program says about its version.
fn version(said: &str) -> Option<[u32; 3]> {
    let word = said.split_whitespace().find(|word| word.starts_with(|c: char| c.is_ascii_digit()) && word.contains('.'))?;
    let mut numbers = word.split(['.', '-']).map(|part| part.parse().unwrap_or(0));
    Some([numbers.next()?, numbers.next()?, numbers.next().unwrap_or(0)])
}

/// `missing`, `old`, `signedOut` or `ready`, and the version.
pub fn state(kind: Kind, path: &OsString) -> (&'static str, String) {
    let Some(program) = find(kind, path) else { return ("missing", String::new()) };
    let ask = |args: &[&str]| {
        let mut ask = command(&program, path);
        ask.args(args);
        answer(ask)
    };
    let Some(number) = ask(&["--version"]).and_then(|(_, said)| version(&said)) else { return ("old", String::new()) };
    let shown = number.map(|part| part.to_string()).join(".");
    if number < kind.least() {
        return ("old", shown);
    }
    let is_ready = ask(&kind.status()).is_some_and(|(is_content, _)| is_content);
    (if is_ready { "ready" } else { "signedOut" }, shown)
}

/// A text as JSON, which is also how TOML writes one.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c.is_control() => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}

/// What the person wants: the words that guide the program, and what it is asked.
pub struct Request<'a> {
    pub kind: Kind,
    /// Empty for the one the program takes by itself.
    pub model: &'a str,
    pub system: &'a str,
    pub input: &'a str,
}

/// A name can be given to a program only when it cannot be taken for an option.
fn is_model(name: &str) -> bool {
    !name.starts_with('-') && name.len() <= 100 && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:/[]".contains(c))
}

fn arguments(request: &Request, relay: &Path, socket: &Path, images: &[PathBuf], features: &str) -> Vec<String> {
    let (relay, socket) = (quoted(&relay.to_string_lossy()), quoted(&socket.to_string_lossy()));
    let model = (!request.model.is_empty()).then(|| ["--model".to_owned(), request.model.to_owned()]);
    let own = |list: &[&str]| list.iter().map(|&one| one.to_owned()).collect::<Vec<_>>();
    let mut args = match request.kind {
        #[cfg(test)]
        Kind::Claude => {
            let mut args = own(&["-p", "--verbose", "--input-format", "stream-json", "--output-format", "stream-json"]);
            args.extend(own(&["--include-partial-messages", "--no-session-persistence", "--disable-slash-commands"]));
            args.extend(own(&["--tools", "", "--setting-sources", "", "--permission-mode", "dontAsk"]));
            args.extend(own(&["--allowedTools", "mcp__inkplane", "--strict-mcp-config", "--mcp-config"]));
            args.push(format!(r#"{{"mcpServers":{{"inkplane":{{"type":"stdio","command":{relay},"args":["--relay",{socket}]}}}}}}"#));
            args.extend(own(&["--system-prompt", request.system]));
            args
        }
        Kind::Codex => {
            let mut args = own(&["exec", "--json", "--ephemeral", "--ignore-user-config", "--ignore-rules"]);
            args.extend(own(&["--skip-git-repo-check", "--sandbox", "read-only"]));
            // It refuses to start with a name it does not know.
            let known = features.lines().filter_map(|line| line.split_whitespace().next());
            let off = known.filter(|name| CODEX_FEATURES.contains(name)).map(|name| format!("features.{name}=false"));
            let settings = [
                "web_search=\"disabled\"".to_owned(),
                "approval_policy=\"never\"".to_owned(),
                "project_doc_max_bytes=0".to_owned(),
                format!("developer_instructions={}", quoted(request.system)),
                format!(
                    "mcp_servers.inkplane={{command={relay},args=[\"--relay\",{socket}],\
                     default_tools_approval_mode=\"approve\",tool_timeout_sec=600,required=true}}"
                ),
            ];
            args.extend(off.chain(settings).flat_map(|setting| ["-c".to_owned(), setting]));
            args.extend(images.iter().map(|image| format!("--image={}", image.display())));
            args
        }
    };
    args.extend(model.into_iter().flatten());
    if request.kind == Kind::Codex {
        args.push("-".to_owned());
    }
    args
}

enum Event {
    /// A line the program wrote.
    Said(String),
    /// A message to the tools of the editor, and who waits for the answer.
    Asked(usize, String),
    /// The program has ended, and this is what it complained about.
    Over(i32, String),
}

/// A program at work. Dropping it stops it.
pub struct Work {
    events: Mutex<Receiver<Event>>,
    callers: Arc<Mutex<HashMap<usize, UnixStream>>>,
    /// The process group while there is one.
    group: Arc<Mutex<Option<i32>>>,
    is_over: Arc<AtomicBool>,
    folder: PathBuf,
}

/// Hand on every line. `make` says what it is.
fn lines(from: impl Read, to: &Sender<Event>, make: impl Fn(String) -> Event) {
    for line in BufReader::new(from).lines() {
        let Ok(line) = line else { return };
        if to.send(make(line)).is_err() {
            return;
        }
    }
}

fn listen(listener: UnixListener, callers: Arc<Mutex<HashMap<usize, UnixStream>>>, is_over: Arc<AtomicBool>, to: Sender<Event>) {
    for (id, caller) in listener.incoming().enumerate() {
        if is_over.load(Ordering::Acquire) {
            return;
        }
        let Ok(caller) = caller else { continue };
        let Ok(back) = caller.try_clone() else { continue };
        held(&callers).insert(id, back);
        let (to, callers) = (to.clone(), callers.clone());
        thread::spawn(move || {
            lines(caller, &to, |line| Event::Asked(id, line));
            held(&callers).remove(&id);
        });
    }
}

/// Wait for the end of a program while its lines are handed on.
fn attend(mut child: Child, group: Arc<Mutex<Option<i32>>>, to: Sender<Event>) {
    let (out, errors) = (child.stdout.take(), child.stderr.take());
    let complaints = thread::spawn(move || {
        let mut all = Vec::new();
        let mut errors = errors?;
        let mut part = [0; 1024];
        while let Ok(count @ 1..) = errors.read(&mut part) {
            all.extend_from_slice(&part[..count]);
            all.drain(..all.len().saturating_sub(MOST_ERRORS));
        }
        Some(String::from_utf8_lossy(&all).trim_end().to_owned())
    });
    if let Some(out) = out {
        lines(out, &to, Event::Said);
    }
    let code = child.wait().ok().and_then(|status| status.code()).unwrap_or(-1);
    *held(&group) = None;
    let _ = to.send(Event::Over(code, complaints.join().ok().flatten().unwrap_or_default()));
}

impl Work {
    /// Ask a program. `folder` is private and holds nothing but the images that go with the request;
    /// it is removed in the end. `relay` is the program that joins it to the socket.
    pub fn start(request: &Request, folder: &Path, relay: &Path, path: &OsString) -> io::Result<Self> {
        if !is_model(request.model) || (request.kind == Kind::Codex && !request.model.is_empty() && !request.model.starts_with("gpt-")) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let program = find(request.kind, path).ok_or(io::ErrorKind::NotFound)?;
        let mut images = fs::read_dir(folder)?.map(|entry| Ok(entry?.path())).collect::<io::Result<Vec<_>>>()?;
        images.sort();
        let features = match request.kind {
            #[cfg(test)]
            Kind::Claude => String::new(),
            Kind::Codex => {
                let mut ask = command(&program, path);
                ask.args(["features", "list"]);
                // Without the list its own tools could not be turned off.
                answer(ask).filter(|(is_content, said)| *is_content && said.contains("shell_tool")).ok_or(io::ErrorKind::Unsupported)?.1
            }
        };
        let (socket, place) = (folder.join("s"), folder.join("work"));
        fs::create_dir(&place)?;
        let listener = UnixListener::bind(&socket)?;
        let mut child = command(&program, path)
            .args(arguments(request, relay, &socket, &images, &features))
            // Every tool is there from the start.
            .env("ENABLE_TOOL_SEARCH", "false")
            .current_dir(place)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let (to, events) = channel();
        let work = Self {
            events: Mutex::new(events),
            callers: Arc::default(),
            group: Arc::new(Mutex::new(Some(child.id() as i32))),
            is_over: Arc::default(),
            folder: folder.to_owned(),
        };
        let input = child.stdin.take();
        let text = request.input.to_owned() + "\n";
        // A program that ends early does not read all of it, which shows in how it ended.
        thread::spawn(move || input.map(|mut input| input.write_all(text.as_bytes())));
        let (callers, is_over, more) = (work.callers.clone(), work.is_over.clone(), to.clone());
        thread::spawn(move || listen(listener, callers, is_over, more));
        let group = work.group.clone();
        thread::spawn(move || attend(child, group, to));
        Ok(work)
    }

    /// Wait for what happens next: lines that begin with `o` for what the program wrote, `m`, a
    /// number and a space for a message to the tools, and in the end `x` with how it ended and its
    /// complaints, which may have several lines.
    pub fn next(&self) -> String {
        let events = held(&self.events);
        let first = events.recv().unwrap_or(Event::Over(-1, String::new()));
        let mut out = Vec::new();
        for event in std::iter::once(first).chain(events.try_iter()) {
            match event {
                Event::Said(line) => out.push(format!("o{line}")),
                Event::Asked(id, line) => out.push(format!("m{id} {line}")),
                Event::Over(code, complaints) => {
                    out.push(format!("x{code} {complaints}"));
                    break;
                }
            }
        }
        out.join("\n")
    }

    /// Answer a message to the tools.
    pub fn tell(&self, id: usize, line: &str) -> bool {
        let caller = held(&self.callers).get(&id).and_then(|caller| caller.try_clone().ok());
        caller.is_some_and(|mut caller| caller.write_all(format!("{line}\n").as_bytes()).is_ok())
    }

    /// End the program, by force when it does not listen, and remove its folder.
    pub fn stop(&self) {
        if !self.is_over.swap(true, Ordering::AcqRel) {
            // The listener waits for somebody to call.
            let _ = UnixStream::connect(self.folder.join("s"));
            let _ = fs::remove_dir_all(&self.folder);
        }
        let Some(group) = *held(&self.group) else { return };
        end(group, TERMINATE);
        let running = self.group.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(2));
            if let Some(group) = *held(&running) {
                end(group, KILL);
            }
        });
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Join standard input and output to a socket until the other side ends.
pub fn relay(socket: &Path) -> io::Result<()> {
    let mut from = UnixStream::connect(socket)?;
    let mut to = from.try_clone()?;
    thread::spawn(move || {
        let _ = io::copy(&mut io::stdin().lock(), &mut to);
        to.shutdown(Shutdown::Write)
    });
    let mut out = io::stdout().lock();
    io::copy(&mut from, &mut out)?;
    out.flush()
}
