use std::fs::OpenOptions;
use std::io;
use std::io::Cursor;
use std::path::PathBuf;
use thiserror::Error;
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

#[derive(Error, Debug)]
pub enum ZipError {
    #[error("I/O error occurred while zipping directory ({0})")]
    IO(#[from] io::Error),
    
    #[error("Walk error occurred while zipping directory ({0})")]
    Walk(#[from] walkdir::Error),

    #[error("Strip error occurred while zipping directory ({0})")]
    Strip(#[from] std::path::StripPrefixError),
    
    #[error("Zip error occurred while zipping directory ({0})")]
    Zip(#[from] zip::result::ZipError)
}

pub fn zip_directory(directory: &PathBuf) -> Result<Vec<u8>, ZipError> {
    let mut buffer: Cursor<Vec<u8>> = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(&mut buffer);

    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated);

    for entry in WalkDir::new(directory) {
        let Ok(entry) = entry else {
            continue
        };
        
        let path = entry.path();
        let name = path.strip_prefix(directory)?;
        
        if path == directory {
            continue;
        }
        
        if path.is_file() {
            zip.start_file_from_path(name, options)?;

            let mut file = OpenOptions::new()
                .read(true)
                .open(&path)?;
            
            io::copy(&mut file, &mut zip)?;
            
            continue;
        }
        
        if path.is_dir() {
            zip.add_directory_from_path(name, options)?;
        }
    }
    
    let cursor = zip.finish()?;
    Ok(std::mem::take(cursor.get_mut()))
}
