//! Programs made here stand for Claude Code and Codex: they show what they were given.
use crate::helper::{Kind, Request, Work, state};
use std::{
    ffi::OsString,
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::{fs::PermissionsExt, net::UnixStream},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const FEATURES: &str = "shell_tool stable true\\nunified_exec stable true\\nmade_up stable true\\nview_image stable true";

struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let place = std::env::temp_dir().join(format!("ink-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&place);
        fs::create_dir(&place).unwrap();
        Self(place)
    }

    fn program(&self, kind: Kind, body: &str) -> OsString {
        let file = self.0.join(kind.name());
        fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        format!("{}:/usr/bin:/bin", self.0.display()).into()
    }

    fn folder(&self) -> PathBuf {
        let folder = self.0.join("request");
        fs::create_dir(&folder).unwrap();
        folder
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Everything until the end, which comes last.
fn all(work: &Work) -> Vec<String> {
    let mut said = Vec::new();
    while !said.last().is_some_and(|line: &String| line.starts_with('x')) {
        said.extend(work.next().split('\n').map(str::to_owned));
    }
    said
}

fn request(kind: Kind) -> Request<'static> {
    Request { kind, model: "", system: "Say \"yes\"\nbriefly", input: "글자 1" }
}

const SHOW: &str = "for one in \"$@\"; do printf '%s\\n' \"[$one]\" | tr '\\n' ' '; echo; done; env; pwd; cat";

#[test]
fn claude_gets_the_tools_of_the_editor_and_none_of_its_own() {
    let place = Place::new("claude");
    let path = place.program(Kind::Claude, SHOW);
    let folder = place.folder();
    let work = Work::start(&Request { model: "opus", ..request(Kind::Claude) }, &folder, Path::new("/A \"b\"/Inkplane"), &path).unwrap();
    let said = all(&work);
    let after = |name: &str| said[said.iter().position(|line| line.starts_with(&format!("o[{name}]"))).unwrap() + 1].trim();
    assert_eq!([after("--tools"), after("--setting-sources")], ["o[]", "o[]"]);
    assert_eq!([after("--allowedTools"), after("--permission-mode"), after("--model")], ["o[mcp__inkplane]", "o[dontAsk]", "o[opus]"]);
    let servers = format!(r#"o[{{"mcpServers":{{"inkplane":{{"type":"stdio","command":"/A \"b\"/Inkplane","args":["--relay","{}"]}}}}}}]"#, folder.join("s").display());
    assert_eq!(after("--mcp-config"), servers);
    assert!(said.iter().any(|line| line == "o글자 1"), "{said:?}");
    assert!(said.iter().any(|line| line.ends_with("/request/work")));
    assert!(!said.iter().any(|line| line.contains("dangerously")));
    assert_eq!(said.last().unwrap(), "x0 ");
    drop(work);
    assert!(!folder.exists(), "the folder is gone");
}

#[test]
fn codex_has_its_own_tools_turned_off_as_far_as_it_knows_them() {
    let place = Place::new("codex");
    let path = place.program(Kind::Codex, &format!("if [ \"$1\" = features ]; then printf '{FEATURES}\\n'; exit; fi\n{SHOW}"));
    let folder = place.folder();
    fs::write(folder.join("0.png"), "picture").unwrap();
    let said = all(&Work::start(&request(Kind::Codex), &folder, Path::new("/Inkplane"), &path).unwrap());
    let has = |text: &str| said.iter().any(|line| line.trim() == format!("o[{text}]"));
    for off in ["shell_tool", "unified_exec", "view_image"] {
        assert!(has(&format!("features.{off}=false")), "{off}");
    }
    assert!(!has("features.browser_use=false") && !has("features.made_up=false"));
    assert!(has("read-only") && has("approval_policy=\"never\"") && has("web_search=\"disabled\"") && has("-"));
    assert!(has(r#"developer_instructions="Say \"yes\"\u000abriefly""#));
    assert!(has(&format!("--image={}", folder.join("0.png").display())));
    // Without the list nothing could be turned off, so nothing is asked.
    let other = Place::new("codex-old");
    let path = other.program(Kind::Codex, "exit 2");
    assert!(Work::start(&request(Kind::Codex), &other.folder(), Path::new("/Inkplane"), &path).is_err());
    let options = Request { model: "--dangerously", ..request(Kind::Codex) };
    assert!(Work::start(&options, &other.0, Path::new("/Inkplane"), &path).is_err());
}

#[test]
fn messages_go_to_the_tools_and_back() {
    let place = Place::new("relay");
    let path = place.program(Kind::Claude, "cat > /dev/null; echo ready; sleep 30");
    let folder = place.folder();
    let work = Work::start(&request(Kind::Claude), &folder, Path::new("/Inkplane"), &path).unwrap();
    assert_eq!(work.next(), "oready");
    let (mut one, mut two) = (UnixStream::connect(folder.join("s")).unwrap(), UnixStream::connect(folder.join("s")).unwrap());
    let long = "가".repeat(300_000);
    for (caller, number) in [(&mut one, 0), (&mut two, 1)] {
        writeln!(caller, "{{\"{number}\":\"{long}\"}}").unwrap();
        assert_eq!(work.next(), format!("m{number} {{\"{number}\":\"{long}\"}}"));
    }
    assert!(work.tell(1, "two") && work.tell(0, "one") && !work.tell(7, "nobody"));
    for (caller, answer) in [(one, "one\n"), (two, "two\n")] {
        let mut line = String::new();
        BufReader::new(caller).read_line(&mut line).unwrap();
        assert_eq!(line, answer);
    }
}

#[test]
fn stopping_ends_a_program_with_everything_it_started() {
    let place = Place::new("stop");
    let path = place.program(Kind::Claude, "sleep 300 & echo $!; echo trouble >&2; wait");
    let folder = place.folder();
    let work = Work::start(&request(Kind::Claude), &folder, Path::new("/Inkplane"), &path).unwrap();
    let child = work.next()[1..].to_owned();
    work.stop();
    assert!(!folder.exists());
    assert_eq!(all(&work).last().unwrap(), "x-1 trouble");
    let is_alive = || std::process::Command::new("kill").args(["-0", &child]).stderr(std::process::Stdio::null()).status().unwrap().success();
    for _ in 0..50 {
        if !is_alive() {
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("{child} is still running");
}

#[test]
fn what_is_missing_old_or_signed_out_is_told_apart() {
    let place = Place::new("state");
    let nowhere = place.0.clone().into_os_string();
    assert_eq!(state(Kind::Claude, &nowhere).0, "missing");
    let claude = |version: &str, code: u8| place.program(Kind::Claude, &format!("[ \"$1\" = --version ] && echo '{version}' && exit; [ \"$1 $2\" = 'auth status' ] && exit {code}; exit 9"));
    assert_eq!(state(Kind::Claude, &claude("2.1.358 (Claude Code)", 0)), ("ready", "2.1.358".into()));
    assert_eq!(state(Kind::Claude, &claude("2.1.358 (Claude Code)", 1)), ("signedOut", "2.1.358".into()));
    assert_eq!(state(Kind::Claude, &claude("1.0.9 (Claude Code)", 0)), ("old", "1.0.9".into()));
    let path = place.program(Kind::Codex, "[ \"$1\" = --version ] && echo 'codex-cli 0.181.0-alpha.2'; exit 0");
    assert_eq!(state(Kind::Codex, &path), ("ready", "0.181.0".into()));
}

#[test]
fn public_helpers_are_codex_only() {
    assert_eq!(Kind::named("claude"), None);
    assert_eq!(Kind::named("codex"), Some(Kind::Codex));
}
