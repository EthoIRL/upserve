use std::{env, fs, thread};
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;
use clap::Parser;
use tracing::{error, info, warn};
use tracing_subscriber::FmtSubscriber;
use xxhash_rust::xxh3::{xxh3_64, Xxh3Builder, Xxh3Default};
use proto::data::config;
use proto::data::config::ClientConfig;
use proto::data::state::State;
use proto::packets::generic::{ContentMetadata, ContentType, GenericPacket, ListPacket, UploadPacket};
use crate::cli::{ApplicationArguments, Commands};
use crate::network::client;

mod network;
mod cli;

fn main() {
    tracing::subscriber::set_global_default(FmtSubscriber::new())
        .expect("Failed to set default tracing subscriber.");

    let args = ApplicationArguments::parse();

    let home = match env::home_dir() {
        Some(home) => home,
        None => {
            error!("Couldn't find home directory, see https://doc.rust-lang.org/std/env/fn.home_dir.html");
            return;
        }
    };

    if !home.join(".upserve").exists() {
        if fs::create_dir(home.join(".upserve")).is_err() {
            error!("Failed to create .upserve directory in your home folder...");
            return;
        }
    }

    let config: ClientConfig = match config::load_config(home.join(".upserve").join("config.toml")) {
        Ok(config) => config,
        Err(err) => {
            error!("Failed to load config: {:#?}", err);
            return;
        }
    };

    let secret = config.shared_secret.clone();
    let client_state = Arc::new(State::new(config, secret));

    proto::setup_exit_handler(client_state.clone());

    let mut stream = match client::connect(client_state.config.master_ip, client_state.config.master_port, client_state.clone()) {
        Ok(stream) => stream,
        Err(err) => {
            error!("Error connecting to master server: {}", err);
            return;
        }
    };

    if let Some(command) = args.command {
        info!("{:#?}", command);
        match command {
            Commands::Upload { path } => {
            },
            Commands::Delete { target } => {
            },
            Commands::List => {
            }
        }
    }
}