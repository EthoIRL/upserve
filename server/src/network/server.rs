use std::io::ErrorKind;
use std::net::TcpListener;
use std::sync::{Arc, RwLock};
use std::sync::atomic::Ordering;
use std::{io, thread};
use std::time::Duration;
use tracing::{info, warn};
use proto::data::config::ServerConfig;
use proto::data::state::{State};
use crate::data::database::UpserveDatabase;
use crate::network::error::TcpServerError;
use crate::network::packets::client::handle_client_packet;

pub fn start_client_listener(server_state: Arc<State<ServerConfig>>, server_database: Arc<RwLock<UpserveDatabase>>) -> Result<(), TcpServerError> {
    let listener = TcpListener::bind(server_state.config.master)?;
    listener.set_nonblocking(true)?;

    info!("Ready & waiting for client connections! ({}:{})", server_state.config.master.ip(), server_state.config.master.port());

    loop {
        if !server_state.running.load(Ordering::Relaxed) {
            return Ok(());
        }

        match listener.accept() {
            Ok((stream, _)) => {
                match stream.peer_addr() {
                    Ok(addr) => {
                        info!("[{}:{}] New incoming client connection!", addr.ip(), addr.port());
                    }
                    Err(err) => {
                        warn!("Failed to get inbound connection ip address! ({})", err);
                        continue;
                    }
                }

                let server_database_clone = server_database.clone();
                let server_state = server_state.clone();
                thread::spawn(move || {
                    let mut packet_sequence: u64 = 0;
                    server_state.generic_connection(stream, |stream, id, data| {
                        handle_client_packet(stream, id, data, &server_state, &server_database_clone, &mut packet_sequence);
                        true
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