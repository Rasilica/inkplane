//! Random access to a `.fig` archive. Only the directory is read when a file opens; images
//! are read when they are drawn and copied without unpacking when the file is saved.

use rustc_hash::FxHashSet;
use std::{
    io::{self, Read, Seek, SeekFrom, Write},
    sync::{Arc, Mutex},
};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

/// Largest single image accepted.
const MAX_IMAGE: u64 = 256 << 20;
const MAX_CANVAS: u64 = 512 << 20;

/// Bytes that can be read at any offset: a file, a browser `Blob` or memory.
pub trait Source: Send + Sync {
    fn size(&self) -> u64;
    fn read_at(&self, offset: u64, out: &mut [u8]) -> io::Result<()>;
}

impl Source for Vec<u8> {
    fn size(&self) -> u64 {
        self.len() as u64
    }

    fn read_at(&self, offset: u64, out: &mut [u8]) -> io::Result<()> {
        let start = usize::try_from(offset).map_err(|_| io::ErrorKind::UnexpectedEof)?;
        let end = start.checked_add(out.len()).ok_or(io::ErrorKind::UnexpectedEof)?;
        out.copy_from_slice(self.get(start..end).ok_or(io::ErrorKind::UnexpectedEof)?);
        Ok(())
    }
}

#[cfg(unix)]
impl Source for std::fs::File {
    fn size(&self) -> u64 {
        self.metadata().map_or(0, |m| m.len())
    }

    fn read_at(&self, offset: u64, out: &mut [u8]) -> io::Result<()> {
        std::os::unix::fs::FileExt::read_exact_at(self, out, offset)
    }
}

const PAGE: usize = 64 << 10;

/// `Read + Seek` over a [`Source`] with one buffered page.
#[derive(Clone)]
pub struct Cursor {
    source: Arc<dyn Source>,
    at: u64,
    page: Vec<u8>,
    page_at: u64,
}

impl Read for Cursor {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let size = self.source.size();
        if out.is_empty() || self.at >= size {
            return Ok(0);
        }
        let held = self.at.checked_sub(self.page_at).filter(|d| *d < self.page.len() as u64);
        if held.is_none() && out.len() >= PAGE {
            let count = (out.len() as u64).min(size - self.at) as usize;
            self.source.read_at(self.at, &mut out[..count])?;
            self.at += count as u64;
            return Ok(count);
        }
        let from = match held {
            Some(from) => from as usize,
            None => {
                self.page.resize((size - self.at).min(PAGE as u64) as usize, 0);
                if let Err(error) = self.source.read_at(self.at, &mut self.page) {
                    self.page.clear();
                    return Err(error);
                }
                self.page_at = self.at;
                0
            }
        };
        let count = out.len().min(self.page.len() - from);
        out[..count].copy_from_slice(&self.page[from..from + count]);
        self.at += count as u64;
        Ok(count)
    }
}

impl Seek for Cursor {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let (base, by) = match to {
            SeekFrom::Start(at) => (at, 0),
            SeekFrom::End(by) => (self.source.size(), by),
            SeekFrom::Current(by) => (self.at, by),
        };
        self.at = base.checked_add_signed(by).ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

pub struct Archive {
    zip: Mutex<ZipArchive<Cursor>>,
    pub canvas_name: String,
}

fn text(error: impl std::fmt::Display) -> String {
    format!("cannot read the archive: {error}")
}

impl Archive {
    pub fn open(source: Arc<dyn Source>) -> Result<Self, String> {
        let cursor = Cursor { source, at: 0, page: Vec::new(), page_at: 0 };
        let zip = ZipArchive::new(cursor).map_err(text)?;
        let canvas_name = zip
            .file_names()
            .flatten()
            .find(|n| matches!(n.as_ref(), "canvas.fig" | "canvas.deck" | "canvas.jam"))
            .ok_or("the archive has no canvas")?
            .into_owned();
        Ok(Self { zip: Mutex::new(zip), canvas_name })
    }

    pub fn read(&self, name: &str, limit: u64) -> Result<Vec<u8>, String> {
        let mut zip = self.zip.lock().map_err(text)?;
        let entry = zip.by_name(name).map_err(text)?;
        let mut out = Vec::with_capacity(entry.size().min(limit) as usize);
        entry.take(limit + 1).read_to_end(&mut out).map_err(text)?;
        match out.len() as u64 <= limit {
            true => Ok(out),
            false => Err(format!("{name} is larger than {limit} bytes")),
        }
    }

    pub fn canvas(&self) -> Result<Vec<u8>, String> {
        self.read(&self.canvas_name, MAX_CANVAS)
    }

    pub fn image(&self, hash: &str) -> Option<Vec<u8>> {
        self.read(&format!("images/{hash}"), MAX_IMAGE).ok()
    }

    pub fn image_names(&self) -> Vec<String> {
        let zip = self.zip.lock().expect("no reader panics while holding the lock");
        zip.file_names()
            .flatten()
            .filter_map(|n| n.strip_prefix("images/").map(str::to_owned))
            .filter(|n| !n.is_empty())
            .collect()
    }
}

/// Write an archive in one pass: `entries` first, then every entry of `old` whose name is new, as
/// it is.
pub fn write<W: Write>(out: W, old: &[Archive], entries: &[(String, Arc<[u8]>)]) -> Result<W, String> {
    let fail = |e: &dyn std::fmt::Display| format!("cannot write the archive: {e}");
    // Each host write creates a Blob. Batch the small writes from raw ZIP copies.
    let capacity = if old.is_empty() { 0 } else { 256 << 10 };
    let mut zip = ZipWriter::new_stream(io::BufWriter::with_capacity(capacity, out));
    let mut written: FxHashSet<String> = entries.iter().map(|(name, _)| name.clone()).collect();
    for (name, bytes) in entries {
        // Everything stored here is already compressed.
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file(name.as_str(), options).map_err(|e| fail(&e))?;
        zip.write_all(bytes).map_err(|e| fail(&e))?;
    }
    for old in old {
        let mut from = old.zip.lock().map_err(text)?;
        for i in 0..from.len() {
            let entry = from.by_index_raw(i).map_err(text)?;
            let name = entry.name().map_err(text)?.into_owned();
            if written.insert(name) {
                zip.raw_copy_file(entry).map_err(|e| fail(&e))?;
            }
        }
    }
    zip.finish().map_err(|e| fail(&e))?.into_inner().into_inner().map_err(|e| fail(e.error()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_fill_does_not_cache_zeroes() {
        use std::sync::atomic::{AtomicBool, Ordering};
        struct Flaky(AtomicBool);
        impl Source for Flaky {
            fn size(&self) -> u64 { 1 }
            fn read_at(&self, _: u64, out: &mut [u8]) -> io::Result<()> {
                if self.0.swap(false, Ordering::Relaxed) { return Err(io::ErrorKind::Interrupted.into()); }
                out[0] = 42;
                Ok(())
            }
        }
        let source = Arc::new(Flaky(AtomicBool::new(true)));
        let mut cursor = Cursor { source, at: 0, page: Vec::new(), page_at: 0 };
        let mut data = [0];
        assert!(cursor.read(&mut data).is_err());
        cursor.read_exact(&mut data).unwrap();
        assert_eq!(data, [42]);
    }

    #[test]
    fn copied_archive_batches_writes_and_reports_final_failure() {
        #[derive(Default)]
        struct Sink(usize, bool);
        impl Write for Sink {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                if self.1 { return Err(io::ErrorKind::WriteZero.into()); }
                self.0 += 1;
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> { Ok(()) }
        }
        let bytes = write(Vec::new(), &[], &[("canvas.fig".into(), Arc::from([42]))]).unwrap();
        let old = [Archive::open(Arc::new(bytes)).unwrap()];
        assert!(write(Sink(0, true), &old, &[]).is_err());
        assert_eq!(write(Sink::default(), &old, &[]).unwrap().0, 1);
    }
}
