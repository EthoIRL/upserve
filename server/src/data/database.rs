use bitcode::{Decode, Encode};
use proto::packets::generic::ContentMetadata;
use std::collections::HashMap;
use std::fs::File;
use std::{fs, io, thread};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use chrono::Utc;
use thiserror::Error;
use tracing::{info, warn};

#[derive(Default, Encode, Decode)]
pub struct UpserveDatabase {
    pub content: HashMap<String, Content>,
    pub data: HashMap<String, Vec<Vec<u8>>>,
}

#[derive(Encode, Decode)]
pub struct Content {
    pub meta_data: ContentMetadata,

    pub file_hash: u64,
    pub total_chunks: u32,
}

#[derive(Error, Debug)]
pub enum LoadError {
    /// Failed to configure database path
    #[error("Path is not correct or is badly set!")]
    BadPath,
    
    /// Failed to load or open database file
    #[error("Database failed to load or open the the file on disk! ({0})")]
    Open(io::Error),

    /// Failed to read database file 
    #[error("Failed to read file. Skipping ({0})")]
    Read(io::Error),

    /// Database file contains no data
    #[error("Missing or no data present within file. Skipping ({0})")]
    NoData(String),

    /// Failed to decode database file
    #[error("Failed to decode database file. Skipping ({0})")]
    Decode(bitcode::Error),
}

#[derive(Error, Debug)]
pub enum SaveError {
    /// Failed to create or truncate preexisting file 
    #[error("Failed to create/truncate database file ({0})")]
    CreateTruncate(io::Error),

    /// Failed to write to database file
    #[error("Failed to write to database file ({0})")]
    Write(io::Error),

    /// Failed to rename temporary database to actual database file
    #[error("Failed to overwrite database file ({0})")]
    Overwrite(io::Error),

    /// Failed to obtain database name as string
    #[error("Failed to obtain database name")]
    BadName,
}

impl UpserveDatabase {
    pub fn load_or_new(path: &PathBuf) -> Result<Self, LoadError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        
        if !path.is_file() {
            return Err(LoadError::BadPath);
        }
        
        let mut database_file = File::open(&path)
            .map_err(|err| LoadError::Open(err))?;

        let mut database_data: Vec<u8> = Vec::new();
        let size = database_file
            .read_to_end(&mut database_data)
            .map_err(|err| LoadError::Read(err))?;

        if size == 0 {
            return Err(LoadError::NoData(path.display().to_string()));
        }

        let database: UpserveDatabase = bitcode::decode(Box::leak(Box::new(database_data)))
            .map_err(|err| LoadError::Decode(err))?;
        
        Ok(database)
    }
    
    pub fn save(&self, path: &PathBuf) -> Result<(), SaveError> {
        let encoded_data = bitcode::encode(self);

        let Some(path_name) = path.to_str() else {
            return Err(SaveError::BadName);
        };

        let temp_name = PathBuf::from_str(&format!("{}-{}", path_name, Utc::now().timestamp()))
            .expect("Failed to generate temporary database name! This shouldn't happen.");

        let mut temp_database_file = File::create(&temp_name)
            .map_err(|err| SaveError::CreateTruncate(err))?;

        temp_database_file
            .write_all(&encoded_data)
            .map_err(|err| SaveError::Write(err))?;

        fs::rename(&temp_name, path)
            .map_err(|err| SaveError::Overwrite(err))?;

        Ok(())
    }
}


pub struct CheckpointOptions {
    pub delay: Duration,

    path: PathBuf
}

impl CheckpointOptions {
    pub fn new(delay: Duration, path: PathBuf) -> Self {
        Self {
            delay,
            path,
        }
    }
}

pub fn background_checkpoints(database: Arc<RwLock<UpserveDatabase>>, options: CheckpointOptions) {
    thread::spawn(move || {
        loop {
            thread::sleep(options.delay);

            let Ok(database) = database.read() else {
                warn!("Failed to acquire read access to database during checkpoint!");
                continue;
            };

            if let Err(err) = database.save(&options.path) {
                warn!("Failed to save database during checkpoint! ({})", err);
            }
        }
    });
}