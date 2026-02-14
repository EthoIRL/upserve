use std::{env, fs, thread};
use std::sync::Arc;
use std::time::Duration;
use tracing::{error, warn};
use tracing_subscriber::FmtSubscriber;
use proto::data::config;
use proto::data::config::ClientConfig;
use proto::data::state::State;
use proto::packets::generic::{GenericPacket, ListPacket};
use proto::packets::packet::HeaderPacket;
use crate::network::client;

mod network;

fn main() {
    tracing::subscriber::set_global_default(FmtSubscriber::new())
        .expect("Failed to set default tracing subscriber.");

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

    thread::sleep(Duration::from_secs(5));

    println!("sending packet!");
    let packet = HeaderPacket::new(ListPacket::ID, client_state.generate_nonce(), Vec::new(), client_state.generate_packet_sequence());

    if let Err(err) = packet.send(&mut stream) {
        warn!("Failed to send list packet! ({})", err);
    }
 
    thread::sleep(Duration::from_secs(10));
}