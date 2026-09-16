use proto::ALLOWED_CHARACTERS;
use proto::data::config::{Secret, Validation, ValidationError};
use rand::RngExt;
use rand::prelude::StdRng;
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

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

    pub upload: Upload,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Upload {
    pub max_mb: Option<u64>,

    #[serde(with = "humantime_serde")]
    pub max_timeout: Duration,

    #[serde(with = "humantime_serde")]
    pub time_per_mb: Duration,

    pub id: Id,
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
                id: Id {
                    length: 4,
                    r#type: IdType::Ascii {
                        set: String::from(
                            "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ-._~!$&'()*+,;=:@%",
                        ),
                    },
                },
            },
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

        match &self.upload.id.r#type {
            IdType::Ascii { set } => {
                if self.upload.id.length < 3 {
                    return Err(ValidationError::ShortId);
                }

                if set.len() < 8 {
                    return Err(ValidationError::NoIdChars);
                }

                if set.chars().any(|char| !ALLOWED_CHARACTERS.contains(char)) {
                    return Err(ValidationError::InvalidId);
                }
            }
            IdType::Unicode => {
                if self.upload.id.length < 1 {
                    return Err(ValidationError::ShortId);
                }
            }
        }

        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Id {
    pub length: usize,

    #[serde(flatten)]
    pub r#type: IdType,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum IdType {
    Ascii { set: String },
    Unicode,
}

impl Id {
    pub fn generate_id(&self) -> String {
        let mut rand: StdRng = rand::make_rng();

        match &self.r#type {
            IdType::Ascii { set } => {
                let mut random_id = String::with_capacity(self.length);

                for index in 0..self.length {
                    let char_index = rand.random_range(0..set.len());

                    random_id.insert(index, set.chars().nth(char_index)
                        .expect("Failed to extract char from allowed character set during id generation."));
                }

                random_id
            }
            IdType::Unicode => (0..self.length).map(|_| rand.random::<char>()).collect(),
        }
    }
}
