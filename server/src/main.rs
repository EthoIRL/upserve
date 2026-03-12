use std::{env, thread};
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::sync::atomic::Ordering;
use std::time::Duration;
use tracing::{error, info};
use tracing_subscriber::FmtSubscriber;
use proto::data::config;
use proto::data::config::ServerConfig;
use proto::data::state::State;
use crate::data::database;
use crate::data::database::{CheckpointOptions, UpserveDatabase};
use crate::network::server;

pub mod network;
pub mod data;

fn main() {
    tracing::subscriber::set_global_default(FmtSubscriber::new())
        .expect("Failed to set default tracing subscriber.");

    let current_directory = env::current_dir()
        .expect("failed to get current directory.");

    let config: ServerConfig = match config::load_config(current_directory.join("config.toml")) {
        Ok(config) => config,
        Err(err) => {
            error!("failed to load config");
            error!(err);
            return;
        }
    };

    let database_path = config.database_location.clone().unwrap_or(current_directory.join("content.db"));
    let database = UpserveDatabase::load_or_new(&database_path);

    let database = match database {
        Ok(database) => Arc::new(RwLock::new(database)),
        Err(err) => {
            info!("Failed to create or load database! ({})", err);
            return;
        }
    };

    let database_checkpoints = CheckpointOptions::new(Duration::from_mins(1), database_path);
    database::background_checkpoints(database.clone(), database_checkpoints);

    let secret = config.shared_secret.clone();
    let server_state = Arc::new(State::new(config, secret));

    setup_shutdown_handler(server_state.clone(), database.clone(), current_directory.join("content.db"));

    let ip = server_state.config.ip.unwrap_or_else(|| IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    let port = server_state.config.port.unwrap_or_else(|| 6242);

    let web_ip = server_state.config.web_ip.unwrap_or_else(|| IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    let web_port = server_state.config.web_port.unwrap_or_else(|| 80);

    let server_database_clone = database.clone();
    let server_state_clone = server_state.clone();
    thread::spawn(move || {
        server::start_web_listener(web_ip, web_port, server_state_clone, server_database_clone)
            .expect("Failed to start web listener! Fatal error!");
    });

    if let Err(_) = server::start_client_listener(ip.clone(), port, server_state, database.clone()) {
        error!("failed to start server listen (IP: {}, Port: {})", ip, port);
        return;
    }
}

pub fn setup_shutdown_handler(server_state: Arc<State<ServerConfig>>, server_database: Arc<RwLock<UpserveDatabase>>, database_directory: PathBuf) {
    ctrlc::set_handler(move || {
        info!("Shutting down gracefully...");
        server_state.running.store(false, Ordering::SeqCst);
        let Ok(database) = server_database.write() else {
            error!("Failed to acquire write access to the database! (catastrophic error!)");
            return;
        };

        info!("Files: {}", database.content.len());

        if let Err(err) = database.save(&database_directory) {
            error!("Failed to save database to disk! (catastrophic error!) ({})", err);
            return;
        };
    }).expect("Error setting Ctrl-C handler");
}