//! A document selected by a native panel. Web content never supplies a file path.
use std::{
    fs::{self, File, Metadata},
    io::{self, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const HEADER: &[u8] = b"PK\x03\x04";
pub(super) const CHUNK: usize = 256 * 1024;

// No ctime: macOS moves it by adding a "last opened" date to every document opened from Finder.
#[derive(Eq, PartialEq)]
struct Stamp {
    id: (u64, u64),
    size: u64,
    modified: (i64, i64),
    links: u64,
    read_only: bool,
}

fn stamp(path: &Path) -> io::Result<Option<Stamp>> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => meta,
        Ok(_) => return Err(io::ErrorKind::InvalidInput.into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    Ok(Some(Stamp {
        id: id(&meta),
        size: meta.len(),
        modified: (meta.mtime(), meta.mtime_nsec()),
        links: meta.nlink(),
        read_only: meta.permissions().readonly(),
    }))
}

fn id(meta: &Metadata) -> (u64, u64) {
    (meta.dev(), meta.ino())
}

struct Stage {
    path: PathBuf,
    file: File,
    length: u64,
    written: u64,
}

impl Stage {
    fn start(beside: &Path, length: u64) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!(".inkplane-{}-{}.part", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = beside.with_file_name(name);
        let file = File::options().create_new(true).write(true).mode(0o600).open(&path)?;
        Ok(Self { path, file, length, written: 0 })
    }

    fn ours(&self) -> io::Result<bool> {
        let mine = id(&self.file.metadata()?);
        Ok(stamp(&self.path)?.is_some_and(|s| s.id == mine))
    }

    fn append(&mut self, chunk: &[u8]) -> io::Result<()> {
        if chunk.is_empty() || chunk.len() > CHUNK || chunk.len() as u64 > self.length - self.written {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if self.written < HEADER.len() as u64 {
            let rest = &HEADER[self.written as usize..];
            let n = rest.len().min(chunk.len());
            if chunk[..n] != rest[..n] {
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
        self.file.write_all(chunk)?;
        self.written += chunk.len() as u64;
        Ok(())
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if self.ours().unwrap_or(false)
            && let Err(e) = fs::remove_file(&self.path)
        {
            eprintln!("Inkplane: could not remove private draft ({:?})", e.kind());
        }
    }
}

pub struct Target {
    path: PathBuf,
    directory: (u64, u64),
    selected: Option<Stamp>,
    stage: Option<Stage>,
}

impl Target {
    pub fn select(path: &Path) -> io::Result<Self> {
        if !path.is_absolute() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?.canonicalize()?;
        let path = parent.join(path.file_name().ok_or(io::ErrorKind::InvalidInput)?);
        Ok(Self { directory: id(&fs::metadata(parent)?), selected: stamp(&path)?, path, stage: None })
    }

    pub fn same(&self, other: &Self) -> bool {
        self.path == other.path || matches!((&self.selected, &other.selected), (Some(a), Some(b)) if a.id == b.id)
    }

    pub fn status(&self) -> io::Result<(u64, i64)> {
        Ok(stamp(&self.path)?
            .map_or((0, 0), |s| (s.size, s.modified.0.saturating_mul(1000).saturating_add(s.modified.1 / 1_000_000))))
    }

    fn check(&self) -> io::Result<()> {
        let parent = self.path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        if id(&fs::metadata(parent)?) != self.directory || stamp(&self.path)? != self.selected {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        Ok(())
    }

    pub fn begin(&mut self, length: u64) -> io::Result<()> {
        let native = self.path.extension().is_some_and(|s| s.eq_ignore_ascii_case("inkplane"));
        if !native
            || self.stage.is_some()
            || length <= HEADER.len() as u64
            || self.selected.as_ref().is_some_and(|v| v.read_only || v.links > 1)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.check()?;
        if self.selected.is_some() {
            // Write access to the folder alone must not bypass a document's permissions.
            File::options().write(true).open(&self.path)?;
        }
        self.stage = Some(Stage::start(&self.path, length)?);
        Ok(())
    }

    pub fn push(&mut self, bytes: &[u8]) -> io::Result<()> {
        let mut part = self.stage.take().ok_or(io::ErrorKind::InvalidInput)?;
        part.append(bytes)?;
        self.stage = Some(part);
        Ok(())
    }

    pub fn finish(&mut self) -> io::Result<()> {
        let part = self.stage.take().ok_or(io::ErrorKind::InvalidInput)?;
        if part.written != part.length || part.file.metadata()?.len() != part.length {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        part.file.sync_all()?;
        if !part.ours()? {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        self.check()?;
        if self.selected.is_none() {
            // Publishing by link also catches a writer arriving after the last check.
            fs::hard_link(&part.path, &self.path)?;
        } else {
            fs::rename(&part.path, &self.path)?;
        }
        drop(part);
        self.selected = stamp(&self.path)?;
        Ok(())
    }

    pub fn abort(&mut self) {
        self.stage = None;
    }
}
