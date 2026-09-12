use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use serde::{Deserialize, Serialize};
use proto::data::config::{Secret, Validation, ValidationError};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ClientConfig {
    pub master: SocketAddr,

    // Any string; can be treated like a password.
    pub shared_secret: String,
    
    #[serde(flatten)]
    pub upload: Upload
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Upload {
    // Total amount of connections to a remote master server... (Multithreading)
    pub connections: usize,
    
    // Total amount of file queued into memory (CHUNK_SIZE * Queue)
    pub queue: usize
}

impl Default for ClientConfig {
    fn default() -> ClientConfig {
        ClientConfig {
            master: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 6242),
            shared_secret: String::from("upserve-default-password-change!"),
            upload: Upload {
                connections: 4,
                queue: 128,
            }
        }
    }
}

impl Secret for ClientConfig {
    fn get_secret(&self) -> &str {
        &self.shared_secret
    }
}

impl Validation for ClientConfig {
    fn validate(&self) -> Result<(), ValidationError> {
        if self.shared_secret.is_empty() {
            return Err(ValidationError::NoSecret);
        }

        if self.shared_secret.len() < 8 {
            return Err(ValidationError::ShortSecret);
        }

        if self.upload.connections < 1 {
            return Err(ValidationError::NoConnections);
        }

        if self.upload.queue < 1 {
            return Err(ValidationError::NoQueue);
        }

        Ok(())
    }
}