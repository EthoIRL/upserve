use bitcode::{Decode, Encode};
use proto::packets::generic::ContentMetadata;
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::{fs, io, thread};
use std::io::{Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use chrono::Utc;
use thiserror::Error;
use tracing::{error, warn};
use xxhash_rust::xxh3::xxh3_64;
use proto::data::config::ServerConfig;

#[derive(Default, Encode, Decode)]
pub struct UpserveDatabase {
    pub content: HashMap<String, Content>,
    
    #[bitcode(skip)]
    pub config: ServerConfig
}

#[derive(Encode, Decode)]
pub struct Content {
    pub meta_data: ContentMetadata,

    pub file_hash: u64,
    pub total_chunks: u32
}

#[derive(Error, Debug)]
pub enum LoadError {
    #[error("Database I/O operation failed ({0})")]
    IO(#[from] io::Error),

    #[error("Database structure is invalid")]
    Invalid,
    
    #[error("Missing or no data present within the database")]
    Empty,

    #[error("Failed to decode metadata file ({0})")]
    Decode(#[from] bitcode::Error),
}

#[derive(Error, Debug)]
pub enum SaveError {
    #[error("Database I/O operation failed ({0})")]
    IO(#[from] io::Error)
}

#[derive(Error, Debug)]
pub enum FileError {
    #[error("Database path does not exist or is incorrect")]
    Path,

    #[error("ID associated with media is missing from disk")]
    Missing,

    #[error("Failed to read/write file to disk ({0})")]
    ReadWrite(#[from] io::Error)
}

impl UpserveDatabase {
    pub fn new(config: ServerConfig) -> Self {
        Self {
            config,
            ..Default::default()
        }
    }
    
    pub fn load(config: ServerConfig) -> Result<Self, LoadError> {
        if !config.database_location.exists() {
            fs::create_dir_all(&config.database_location)?;
            return Ok(Self::new(config));
        }
        
        let metadata_path = config.database_location
            .join("metadata.db");

        if !metadata_path.exists() {
            return Ok(Self::new(config));
        }

        if !metadata_path.is_file() {
            return Err(LoadError::Invalid);
        }
        
        let database_data = fs::read(&metadata_path)?;

        if database_data.is_empty() {
            return Err(LoadError::Empty);
        }

        let mut database: UpserveDatabase = bitcode::decode(&database_data)?;
        database.config = config;
        
        Ok(database)
    }
    
    pub fn save_to_disk(&self) -> Result<(), SaveError> {
        let encoded_data = bitcode::encode(self);

        let temp = &self.config.database_location
            .join(format!("metadata.db-{}", Utc::now().timestamp()));

        fs::write(temp, &encoded_data)?;
        fs::rename(temp, self.config.database_location.join("metadata.db"))?;

        Ok(())
    }
    
    fn get_media_path(&self, id: &str) -> Result<PathBuf, FileError> {
        if !self.config.database_location.exists() {
            return Err(FileError::Path)
        }
        
        let name = xxh3_64(id.as_bytes())
            .to_string();
        
        Ok(self.config.database_location.join(name))
    }
    
    pub fn get_media(&self, id: &str) -> Result<Vec<u8>, FileError> {
        let file_path = self.get_media_path(id)?;
        
        if !file_path.exists() {
            return Err(FileError::Missing);
        }
        
        Ok(fs::read(&file_path)?)
    }
    
    pub fn save_media_chunk(&self, id: &str, offset: u64, data: Vec<u8>) -> Result<(), FileError> {
        let file_path = self.get_media_path(id)?;
        
        let mut file = OpenOptions::new()
            .append(true)
            .create(true)
            .open(file_path)?;
            
        file.seek(SeekFrom::Start(offset))?;
        file.write_all(&data)?;
            
        Ok(())
    }
    
    pub fn delete_media(&self, id: &str) -> Result<(), FileError> {
        let file_path = self.get_media_path(id)?; 
        
        if file_path.exists() {
            fs::remove_file(file_path)?;        
        }
    
        Ok(())
    }
}

pub struct CheckpointOptions {
    pub delay: Duration
}

impl CheckpointOptions {
    pub fn new(delay: Duration) -> Self {
        Self {
            delay,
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

            if let Err(err) = database.save_to_disk() {
                error!("Failed to save database during checkpoint save!");
                error!("{:#?}", err);
            }
        }
    });
}