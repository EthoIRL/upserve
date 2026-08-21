use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use crate::ALLOWED_CHARACTERS;

pub trait Secret {
    fn get_secret(&self) -> &str;
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ClientConfig {
    pub master: SocketAddr,

    // Any string; can be treated like a password.
    pub shared_secret: String,
    
    pub ids: (usize, String)
}

impl Default for ClientConfig {
    fn default() -> ClientConfig {
        ClientConfig {
            master: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 6242),
            shared_secret: String::from("upserve-default-password-change!"),
            ids: (4, String::from("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_-+~"))
        }
    }
}

impl Secret for ClientConfig {
    fn get_secret(&self) -> &str {
        &self.shared_secret
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ServerConfig {
    // Any string; can be treated like a password.
    // Ensures AES-256-GCM secure communications
    pub shared_secret: String,

    pub master: SocketAddr,
    pub web: SocketAddr,

    pub open_graph_url: String,

    // Location to database e.g. /data/upserve/content.db
    pub database_location: PathBuf,
    
    pub upload: Upload
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Upload {
    pub max_mb: Option<u64>,

    #[serde(with = "humantime_serde")]
    pub max_timeout: Duration,
    
    #[serde(with = "humantime_serde")]
    pub time_per_mb: Duration
}

impl Default for ServerConfig {
    fn default() -> ServerConfig {
        ServerConfig {
            shared_secret: String::from("upserve-default-password-change!"),
            master: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 6242),
            web: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 80),
            open_graph_url: String::from("http://0.0.0.0:80"),
            database_location: PathBuf::from_str("./database")
                .expect("Failed to create config database location"),
            upload: Upload {
                max_mb: Some(500),
                max_timeout: Duration::from_mins(5),
                time_per_mb: Duration::from_millis(300),
            }
        }
    }
}

impl Secret for ServerConfig {
    fn get_secret(&self) -> &str {
        &self.shared_secret
    }
}

#[derive(Error, Debug)]
pub enum LoadError {
    #[error("failed to deserialize toml configuration file: ({0})")]
    Deserialization(#[from] toml::de::Error),

    #[error("failed to serialize toml configuration file: ({0})")]
    Serialization(#[from] toml::ser::Error),

    #[error("filesystem action failed: ({0})")]
    IO(#[from] std::io::Error),

    #[error("{0}")]
    Validation(#[from] ValidationError)
}


#[derive(Error, Debug)]
pub enum ValidationError {
    #[error("Secret is missing")]
    NoSecret,

    #[error("Secret is too short; Secret length >= 8")]
    ShortSecret,

    #[error("Id is too short; Id length >= 3")]
    ShortId,

    #[error("Id has no characters; Id characters >= 8")]
    NoIdChars,

    #[error("Id has invalid characters")]
    InvalidId,
}

pub trait Validation {
    fn validate(&self) -> Result<(), ValidationError>;
}

impl Validation for ClientConfig {
    fn validate(&self) -> Result<(), ValidationError> {
        if self.shared_secret.is_empty() {
            return Err(ValidationError::NoSecret);
        }

        if self.shared_secret.len() < 8 {
            return Err(ValidationError::ShortSecret);
        }
        
        if self.ids.0 < 3 {
            return Err(ValidationError::ShortId);
        }
        
        if self.ids.1.len() < 8 {
            return Err(ValidationError::NoIdChars);
        }
        
        if self.ids.1.chars().any(|char| !ALLOWED_CHARACTERS.contains(char)) {
            return Err(ValidationError::InvalidId);
        }

        Ok(())
    }
}

impl Validation for ServerConfig {
    fn validate(&self) -> Result<(), ValidationError> {
        if self.shared_secret.is_empty() {
            return Err(ValidationError::NoSecret);
        }

        if self.shared_secret.len() < 8 {
            return Err(ValidationError::ShortSecret);
        }

        Ok(())
    }
}

pub fn load_config<T: Serialize + for<'a> Deserialize<'a> + Default + Validation>(path: PathBuf) -> Result<T, LoadError> {
    if !path.exists() {
        let config = T::default();
        save_config(&config, path)?;
        return Ok(config);
    }

    let content = fs::read_to_string(&path)?;

    if content.is_empty() {
        let config = T::default();
        save_config(&config, path)?;
        return Ok(config);
    }

    let config: T = toml::from_str(&content)?;
    config.validate()?;

    Ok(config)
}

pub fn save_config<T: Serialize + for<'a> Deserialize<'a> + Default>(config: &T, path: PathBuf) -> Result<(), LoadError> {
    let toml_str = toml::to_string_pretty(config)?;
    fs::write(path, toml_str)?;
    Ok(())
}