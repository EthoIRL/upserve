use std::env;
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
use crate::network::{server, web};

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
            error!("{}", err);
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

    if let Err(err) = web::start_web_listener(server_state.clone(), database.clone()) {
        error!("Failed to start frontend web server! ({})", err);
        return;
    }

    if let Err(err) = server::start_client_listener(server_state.clone(), database.clone()) {
        error!("Failed to start backend client server! ({})", err);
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

        info!("{} files saved to disk!", database.content.len());

        if let Err(err) = database.save(&database_directory) {
            error!("Failed to save database to disk! (catastrophic error!) ({})", err);
            return;
        };
    }).expect("Error setting Ctrl-C handler");
}