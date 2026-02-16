use std::error::Error;
use std::io::ErrorKind;
use std::net::{IpAddr, TcpStream};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use aes_gcm::aead::{Aead, Payload};
use aes_gcm::Nonce;
use chrono::Utc;
use tracing::{error, info, warn};
use proto::data::config::ClientConfig;
use proto::data::state::State;
use proto::packets::packet::HeaderPacket;
use crate::network::packets::server::handle_server_packet;

// After 250ms in between sending and receiving has passed do not accept packet
const DO_NOT_ACCEPT_MS: i64 = 250;

pub fn connect(ip: IpAddr, port: u16, client_state: Arc<State<ClientConfig>>) -> Result<TcpStream, Box<dyn Error>> {
    let stream = TcpStream::connect((ip, port))?;

    let client_state = client_state.clone();
    let stream_reader = stream.try_clone()?;
    thread::spawn(move || {
        client_listener(stream_reader, client_state);
    });

    Ok(stream)
}

pub fn client_listener(mut stream: TcpStream, client_state: Arc<State<ClientConfig>>) {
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
        if !client_state.running.load(Ordering::Relaxed) {
            info!("Network listener shutdown");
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

        match &client_state.cipher.decrypt(&nonce, packet_payload) {
            Err(_) => {
                warn!("Failed to decrypt client packet payload! (Corruption, or malicious intent?) ignoring.");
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
                    error!("Packet sequence mismatch! (Server: {}?, Client: {}), disconnecting...", packet_sequence, packet.challenge.packet_sequence);
                    return;
                }
                packet_sequence += 1;

                handle_server_packet(&mut stream, packet.id, decrypted_data, &client_state);
            }
        }
    }
}