use std::io::ErrorKind;
use std::net::{IpAddr, TcpListener, TcpStream};
use std::sync::{Arc, RwLock};
use std::sync::atomic::Ordering;
use std::{io, thread};
use std::time::Duration;
use aes_gcm::aead::{Aead, Payload};
use aes_gcm::Nonce;
use chrono::Utc;
use thiserror::Error;
use tracing::{error, info, warn};
use proto::data::config::ServerConfig;
use proto::data::state::State;
use proto::packets::packet::HeaderPacket;
use crate::data::database::UpserveDatabase;
use crate::network::packets::client::handle_client_packet;

// After 250ms in between sending and receiving has passed do not accept packet
const DO_NOT_ACCEPT_MS: i64 = 250;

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
                    handle_client(stream, &server_state, server_database_clone);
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

fn handle_client(mut stream: TcpStream, server_state: &Arc<State<ServerConfig>>, server_database: Arc<RwLock<UpserveDatabase>>) {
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
        if !server_state.running.load(Ordering::Relaxed) {
            return;
        }

        if let Err(err) = HeaderPacket::read(&mut packet, &mut stream, &mut buffer) {
            if err.kind() == ErrorKind::WouldBlock {
                thread::sleep(Duration::from_millis(10));
                continue;
            }

            if err.kind() == ErrorKind::ConnectionReset {
                return;
            }

            warn!("Failed to get packet ({})", err);
            warn!("Client forceable disconnected");
            return;
        }

        info!("Incoming: [{}]", packet);
        
        let nonce = Nonce::from_slice(&packet.nonce);

        let packet_payload = Payload {
            msg: &packet.data,
            aad: &packet.challenge.encode(),
        };

        match &server_state.cipher.decrypt(&nonce, packet_payload) {
            Err(_) => {
                warn!("Failed to decrypt client packet payload! (Corruption, or malicious intent unknown?) ignoring.");
                continue;
            },
            Ok(decrypted_data) => {
                // I'm assuming if the data was decrypted successfully this also authenticates the AAD Message.

                let now = Utc::now()
                    .timestamp_millis();

                let packet_time = packet.challenge.timestamp
                    .checked_sub(now).
                    unwrap_or(i64::MAX);

                if packet_time.abs() > DO_NOT_ACCEPT_MS {
                    error!("Packet took way too long; Replay attack or malformed packet? disconnecting...");
                    return;
                }

                if packet_sequence != packet.challenge.packet_sequence {
                    error!("Packet sequence mismatch! (Server: {}, Client: {}?), disconnecting...", packet_sequence, packet.challenge.packet_sequence);
                    return;
                }
                packet_sequence += 1;

                handle_client_packet(&mut stream, packet.id, decrypted_data, &server_state, &server_database);
            }
        }
    }
}