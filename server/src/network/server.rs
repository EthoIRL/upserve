use std::io::ErrorKind;
use std::net::{IpAddr, TcpListener};
use std::sync::{Arc, RwLock};
use std::sync::atomic::Ordering;
use std::{io, thread};
use std::time::Duration;
use thiserror::Error;
use tracing::{error, info, warn};
use proto::data::config::ServerConfig;
use proto::data::state::{State};
use crate::data::database::UpserveDatabase;
use crate::network::packets::client::handle_client_packet;

#[derive(Error, Debug)]
pub enum ServerStartError {
    #[error("Failed to bind to a local address! ({0})")]
    BindError(#[from] io::Error),
    #[error("Unknown error occurred while starting the server")]
    Unknown,
}

pub fn start_listening(ip: IpAddr, port: u16, server_state: Arc<State<ServerConfig>>, server_database: Arc<RwLock<UpserveDatabase<'static>>>) -> Result<(), ServerStartError> {
    let listener = TcpListener::bind((ip, port))?;
    listener.set_nonblocking(true)?;

    info!("Running on {}:{}", ip, port);
    info!("Ready and waiting for connections");

    loop {
        if !server_state.running.load(Ordering::Relaxed) {
            return Ok(());
        }

        match listener.accept() {
            Ok((stream, _)) => {
                let server_database_clone = server_database.clone();
                let server_state = server_state.clone();
                thread::spawn(move || {
                    server_state.generic_connection(stream, |stream, id, data| {
                        handle_client_packet(stream, id, data, &server_state, &server_database_clone);
                    });
                });
            },
            Err(err) => {
                if err.kind() == ErrorKind::WouldBlock {
                    thread::sleep(Duration::from_millis(10));
                    continue;
                }

                warn!("Error accepting connection ({})", err);
            }
        }
    }
}