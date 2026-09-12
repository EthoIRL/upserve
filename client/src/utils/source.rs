use std::fs::File;
use std::io;
use std::io::{Cursor, Read, Seek, SeekFrom};

pub enum Source {
    File(File),
    Other(Cursor<Vec<u8>>),
}

impl Read for Source {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Source::File(file) => file.read(buf),
            Source::Other(cursor) => cursor.read(buf),
        }
    }
}

impl Seek for Source {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        match self {
            Source::File(file) => file.seek(pos),
            Source::Other(cursor) => cursor.seek(pos),
        }
    }
}
