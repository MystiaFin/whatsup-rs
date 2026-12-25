use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// a few bytes can stand for a million pixels, so the flag is checked often
const MOST_AT_ONCE: usize = 1024;

/// A compressed file that ends with an error once nobody wants its pictures any more.
/// The decoders cannot be told to stop, but all of them have to read.
pub struct Source {
    file: Cursor<Arc<[u8]>>,
    stop: Arc<AtomicBool>,
}

impl Source {
    pub fn new(file: Arc<[u8]>, stop: Arc<AtomicBool>) -> Self {
        Self {
            file: Cursor::new(file),
            stop,
        }
    }
}

impl Read for Source {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(io::Error::other("stopped"));
        }

        let length = buffer.len().min(MOST_AT_ONCE);

        self.file.read(&mut buffer[..length])
    }
}

impl Seek for Source {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.file.seek(position)
    }
}
