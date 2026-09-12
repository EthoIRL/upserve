use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use thiserror::Error;

pub trait Secret {
    fn get_secret(&self) -> &str;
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
    Validation(#[from] ValidationError),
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

    #[error("Must have at least a single connection")]
    NoConnections,

    #[error("Must have at least a single chunk queue")]
    NoQueue,
}

pub trait Validation {
    fn validate(&self) -> Result<(), ValidationError>;
}

pub fn load_config<T: Serialize + for<'a> Deserialize<'a> + Default + Validation>(
    path: PathBuf,
) -> Result<T, LoadError> {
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

pub fn save_config<T: Serialize + for<'a> Deserialize<'a> + Default>(
    config: &T,
    path: PathBuf,
) -> Result<(), LoadError> {
    let toml_str = toml::to_string_pretty(config)?;
    fs::write(path, toml_str)?;
    Ok(())
}
