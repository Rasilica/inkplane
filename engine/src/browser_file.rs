use crate::fig::Source;
use std::io;

#[link(wasm_import_module = "host")]
unsafe extern "C" {
    /// Fill `len` bytes at `at` with an opened file from `offset`. Returns 0 when it cannot.
    fn read(file: u32, offset: f64, at: *mut u8, len: usize) -> i32;
}

/// A file the browser has open. Only the parts asked for are read.
pub(crate) struct HostFile {
    pub file: u32,
    pub size: u64,
}

impl Source for HostFile {
    fn size(&self) -> u64 {
        self.size
    }

    fn read_at(&self, offset: u64, out: &mut [u8]) -> io::Result<()> {
        if offset.checked_add(out.len() as u64).is_none_or(|end| end > self.size) {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        // SAFETY: the host writes exactly `out.len()` bytes into a buffer borrowed for this call.
        let done = unsafe { read(self.file, offset as f64, out.as_mut_ptr(), out.len()) };
        if done == 0 { Err(io::ErrorKind::Other.into()) } else { Ok(()) }
    }
}
