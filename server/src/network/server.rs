use std::io::ErrorKind;
use std::net::{IpAddr, TcpListener, TcpStream};
use std::sync::{Arc, RwLock};
use std::sync::atomic::Ordering;
use std::{io, thread};
use std::time::Duration;
use thiserror::Error;
use tracing::{error, info, warn};
use proto::data::config::ServerConfig;
use proto::data::state::{PollError, State};
use proto::packets::packet::HeaderPacket;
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
                    handle_connection(stream, &server_state, server_database_clone);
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

fn handle_connection(mut stream: TcpStream, server_state: &Arc<State<ServerConfig>>, server_database: Arc<RwLock<UpserveDatabase>>) {
    let mut buffer: [u8; 4] = [0u8; 4];
    let mut packet = HeaderPacket::default();

    let mut packet_sequence: u64 = 0;

    let peer_address = match stream.peer_addr() {
        Ok(addr) => addr.ip(),
        Err(err) => {
            warn!("Failed to get peer_addr, closing connection. ({})", err);
            return
        },
    };

    info!("Remote client connected [{}]", peer_address);

    loop {
        match server_state.poll_packet(&mut stream, &mut buffer, &mut packet, &mut packet_sequence) {
            Ok(data) => {
                handle_client_packet(&mut stream, packet.id, data, &server_state, &server_database);
            }
            Err(err) => {
                match err {
                    PollError::IoBlock => {
                        continue;
                    },
                    generic => {
                        warn!("{}", generic);
                        return;
                    }
                }
            }
        }
    }
}