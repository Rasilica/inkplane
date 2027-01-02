//! `inkplane live`: a document in windows of the browser, saved as it changes.

use crate::{
    files::{self, Result},
    flags::Flags,
    http::Windows,
    hub::Hub,
};
use inkplane_engine::api::Session;
use std::{
    fs::{self, File, Metadata},
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::Duration,
};

/// Changes that come within this time are saved together.
const REST: Duration = Duration::from_millis(700);
const WINDOW: &str = "Inkplane.html";

/// The HTML file of the editor: the one asked for, or the one beside this program.
pub fn window(flags: &Flags) -> Result<PathBuf> {
    if let Some(path) = flags.get("window") {
        return Ok(path.into());
    }
    let program = std::env::current_exe().and_then(|p| p.canonicalize()).map_err(|e| e.to_string())?;
    let beside = program.with_file_name(WINDOW);
    if beside.exists() { Ok(beside) } else { Err(format!("{} is missing; name the file of the editor with --window", beside.display())) }
}

pub fn port(flags: &Flags) -> Result<u16> {
    flags.get("port").map_or(Ok(0), |p| p.parse().map_err(|_| "--port has to be a number up to 65535".into()))
}

/// Where changes go. A file of another program or format stays as it is.
fn target(file: &Path, flags: &Flags) -> Result<PathBuf> {
    if let Some(out) = flags.get("out") {
        let out = PathBuf::from(out);
        let own = out == file && files::extension(file) == "inkplane";
        return if out.exists() && !flags.has("overwrite") && !own { Err(format!("{} exists already; pass --overwrite", out.display())) } else { Ok(out) };
    }
    if files::extension(file) == "inkplane" {
        return Ok(file.to_owned());
    }
    let beside = file.with_file_name(format!("{}.inkplane", files::stem(file)));
    if beside.exists() {
        return Err(format!("{} exists already; open that one, or name another with -o", beside.display()));
    }
    Ok(beside)
}

/// A different replacement can have the same length and modification time.
#[derive(PartialEq)]
struct Stamp {
    modified: std::time::SystemTime,
    len: u64,
    #[cfg(unix)]
    inode: u64,
}

fn stamp(meta: Metadata) -> std::io::Result<Stamp> {
    Ok(Stamp {
        modified: meta.modified()?,
        len: meta.len(),
        #[cfg(unix)]
        inode: std::os::unix::fs::MetadataExt::ino(&meta),
    })
}

#[derive(Default)]
struct Saved {
    seq: u64,
    stamp: Option<Stamp>,
}

struct Saver {
    hub: Arc<Hub>,
    path: PathBuf,
    saved: Mutex<Saved>,
}

impl Saver {
    fn save(&self) -> Result<()> {
        let mut saved = self.saved.lock().unwrap_or_else(PoisonError::into_inner);
        let copy = self.hub.copy();
        if copy.seq == saved.seq {
            return Ok(());
        }
        let mut next = Saved { seq: copy.seq, stamp: None };
        let failed = |e: std::io::Error| format!("{}: {e}", self.path.display());
        // Keep other live writers off this revision while the complete file replaces it.
        let _lock = if saved.stamp.is_some() {
            let file = File::open(&self.path).map_err(failed)?;
            file.try_lock().map_err(|e| format!("{}: {e}", self.path.display()))?;
            Some(file)
        } else {
            None
        };
        files::write(&self.path, saved.stamp.is_some(), |out| {
            // shortcut: the picture for file lists stays the one of the opened file; `inkplane convert` renews it.
            copy.save(None, &mut *out)?;
            out.flush().map_err(failed)?;
            next.stamp = Some(out.get_ref().metadata().and_then(stamp).map_err(failed)?);
            if let Some(before) = &saved.stamp
                && fs::metadata(&self.path).and_then(stamp).map_err(failed)? != *before
            {
                return Err(format!("{} changed elsewhere; save a copy in the editor", self.path.display()));
            }
            Ok(())
        })?;
        *saved = next;
        Ok(())
    }
}

pub fn run(file: &str, flags: &Flags) -> Result<()> {
    let from = Path::new(file);
    let path = target(from, flags)?;
    if !files::is_document(&path) {
        return Err(format!("{} has to end in .inkplane or .fig", path.display()));
    }
    let existing = from.try_exists().map_err(|e| format!("{file}: {e}"))?;
    let replace = (existing && path == from && files::extension(from) == "inkplane")
        || (flags.get("out").is_some() && flags.has("overwrite") && path.exists());
    let saved = if replace {
        Some(fs::metadata(&path).and_then(stamp).map_err(|e| format!("{}: {e}", path.display()))?)
    } else {
        None
    };
    let session = if existing { files::open(from)? } else { Session::blank(files::fonts()) };
    let hub = Hub::new(&session.ed.doc, session.ed.origin.clone(), files::stem(&path), true)?;
    drop(session);
    let windows = Windows::open(window(flags)?, port(flags)?)?;
    windows.show(Some(hub.clone()))?;
    let saver = Arc::new(Saver { hub: hub.clone(), path: path.clone(), saved: Mutex::new(Saved { seq: 0, stamp: saved }) });
    let last = saver.clone();
    ctrlc::set_handler(move || {
        let code = match last.save() {
            Ok(()) => 0,
            Err(error) => {
                eprintln!("inkplane: {error}");
                2
            }
        };
        std::process::exit(code);
    })
    .map_err(|e| e.to_string())?;
    let mut out = std::io::stdout().lock();
    writeln!(out, "{}\nChanges are saved to {}. Press Ctrl+C to stop.", windows.address(), path.display()).and_then(|()| out.flush()).map_err(|e| e.to_string())?;
    drop(out);
    let mut seen = 0;
    loop {
        hub.wait_for_changes(seen);
        thread::sleep(REST);
        seen = hub.seq();
        // The next change tries again; the document is still open in the windows.
        let written = match saver.save() {
            Ok(()) => Some(saver.saved.lock().unwrap_or_else(PoisonError::into_inner).seq),
            Err(error) => {
                eprintln!("inkplane: {error}");
                None
            }
        };
        *hub.disk.lock().unwrap_or_else(PoisonError::into_inner) = written;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flags(line: &str) -> Flags {
        Flags::read(&line.split_whitespace().map(str::to_owned).collect::<Vec<_>>()).unwrap()
    }

    #[test]
    fn naming_the_input_fig_as_output_needs_explicit_overwrite() {
        let fig = std::env::temp_dir().join(format!("inkplane-original-{}.fig", std::process::id()));
        std::fs::write(&fig, "source").unwrap();
        let out = format!("-o {}", fig.display());
        assert!(target(&fig, &flags(&out)).unwrap_err().contains("--overwrite"));
        assert!(target(&fig, &flags(&format!("{out} --overwrite"))).is_ok());
        std::fs::remove_file(fig).unwrap();
    }

    #[test]
    fn first_autosave_does_not_replace_a_late_file_and_can_retry() {
        let folder = std::env::temp_dir().join(format!("inkplane-autosave-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let path = target(&folder.join("card.fig"), &flags("")).unwrap();
        let mut session = Session::blank(files::fonts());
        let mut seat = crate::seat::Seat::new(&mut session, "Card".into()).unwrap();
        let saver = Saver { hub: seat.hub(), path: path.clone(), saved: Mutex::default() };
        let rect = session.call("create_node", &serde_json::json!({"type": "RECTANGLE"})).unwrap();
        seat.sync(&mut session).unwrap();

        std::fs::write(&path, b"someone else's design").unwrap();
        assert!(saver.save().unwrap_err().contains("exists already"));
        assert_eq!(std::fs::read(&path).unwrap(), b"someone else's design");
        std::fs::remove_file(&path).unwrap();
        saver.save().unwrap();

        session.call("update_node", &serde_json::json!({"id": rect["id"], "set": {"name": "revision two"}})).unwrap();
        seat.sync(&mut session).unwrap();
        saver.save().unwrap();
        let layer = files::open(&path).unwrap().call("get_node", &serde_json::json!({"id": rect["id"]})).unwrap();
        assert_eq!(layer["name"], "revision two");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn autosave_keeps_changes_made_by_another_process() {
        let folder = std::env::temp_dir().join(format!("inkplane-elsewhere-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let mut session = Session::blank(files::fonts());
        let mut seat = crate::seat::Seat::new(&mut session, "Shared".into()).unwrap();
        let mut writers = Vec::new();
        session.call("create_node", &serde_json::json!({"type": "FRAME"})).unwrap();
        seat.sync(&mut session).unwrap();
        for name in ["replace", "edit", "remove", "busy"] {
            let path = folder.join(format!("{name}.inkplane"));
            let saver = Saver { hub: seat.hub(), path, saved: Mutex::default() };
            saver.save().unwrap();
            writers.push(saver);
        }
        session.call("create_node", &serde_json::json!({"type": "TEXT", "characters": "second"})).unwrap();
        seat.sync(&mut session).unwrap();

        let [replace, edit, remove, busy] = writers.as_slice() else { unreachable!() };
        let other = folder.join("from-another-window.inkplane");
        std::fs::write(&other, b"someone else's work").unwrap();
        std::fs::rename(other, &replace.path).unwrap();
        std::fs::write(&edit.path, b"external edit").unwrap();
        std::fs::remove_file(&remove.path).unwrap();
        let lock = std::fs::File::open(&busy.path).unwrap();
        lock.try_lock().unwrap();
        for saver in &writers {
            assert!(saver.save().is_err(), "{}", saver.path.display());
        }
        assert_eq!(std::fs::read(&replace.path).unwrap(), b"someone else's work");
        assert_eq!(std::fs::read(&edit.path).unwrap(), b"external edit");
        assert!(!remove.path.exists());
        drop(lock);
        busy.save().unwrap();
        assert_eq!(files::open(&busy.path).unwrap().ed.doc.len(), 4);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn only_documents_of_inkplane_are_saved_over() {
        let folder = std::env::temp_dir().join(format!("inkplane-live-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let [fig, own] = ["a.fig", "a.inkplane"].map(|name| folder.join(name));
        assert_eq!(target(&fig, &flags("")).unwrap(), own);
        assert_eq!(target(&own, &flags("")).unwrap(), own);
        std::fs::write(&own, "x").unwrap();
        assert!(target(&fig, &flags("")).unwrap_err().contains("exists already"));
        assert!(target(&fig, &flags(&format!("-o {}", own.display()))).is_err());
        assert_eq!(target(&fig, &flags(&format!("-o {} --overwrite", own.display()))).unwrap(), own);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
