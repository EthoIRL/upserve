use std::error::Error;
use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::path::PathBuf;
use std::str::FromStr;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct ClientConfig {
    pub master: SocketAddr,

    // Any string; can be treated like a password.
    pub shared_secret: String,

    pub debug: bool,
}

impl Default for ClientConfig {
    fn default() -> ClientConfig {
        ClientConfig {
            master: SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), 6242),
            shared_secret: String::from("upserve-default-password-change!"),
            debug: false
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ServerConfig {
    // Any string; can be treated like a password.
    // Ensures AES-256-GCM secure communications
    pub shared_secret: String,

    pub master: SocketAddr,
    pub web: SocketAddr,

    pub open_graph_url: String,

    // Location to database e.g. /data/upserve/content.db
    pub database_location: Option<PathBuf>,

    pub debug: bool,
}

impl Default for ServerConfig {
    fn default() -> ServerConfig {
        ServerConfig {
            shared_secret: String::from("upserve-default-password-change!"),
            master: SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), 6242),
            web: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 80),
            open_graph_url: String::from("http://0.0.0.0:80"),
            database_location: None,
            debug: true
        }
    }
}

pub fn load_config<T: Serialize + for<'a> Deserialize<'a> + Default>(path: PathBuf) -> Result<T, Box<dyn Error>> {
    if !path.exists() {
        let config = T::default();
        save_config(&config, path)?;
        return Ok(config);
    }

    let content = fs::read_to_string(path)?;
    let config: T = toml::from_str(&content)?;
    Ok(config)
}

pub fn save_config<T: Serialize + for<'a> Deserialize<'a> + Default>(config: &T, path: PathBuf) -> Result<(), Box<dyn Error>> {
    let toml_str = toml::to_string_pretty(config)?;
    fs::write(path, toml_str)?;
    Ok(())
}