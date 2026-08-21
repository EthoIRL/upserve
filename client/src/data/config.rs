use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use serde::{Deserialize, Serialize};
use proto::ALLOWED_CHARACTERS;
use proto::data::config::{Secret, Validation, ValidationError};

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