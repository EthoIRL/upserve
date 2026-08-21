use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;
use serde::{Deserialize, Serialize};
use proto::ALLOWED_CHARACTERS;
use proto::data::config::{Secret, Validation, ValidationError};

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
    pub time_per_mb: Duration,

    pub ids: (usize, String)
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
                ids: (4, String::from("0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_-+~"))
            }
        }
    }
}

impl Secret for ServerConfig {
    fn get_secret(&self) -> &str {
        &self.shared_secret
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

        if self.upload.ids.0 < 3 {
            return Err(ValidationError::ShortId);
        }

        if self.upload.ids.1.len() < 8 {
            return Err(ValidationError::NoIdChars);
        }

        if self.upload.ids.1.chars().any(|char| !ALLOWED_CHARACTERS.contains(char)) {
            return Err(ValidationError::InvalidId);
        }

        Ok(())
    }
}