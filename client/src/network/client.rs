use std::error::Error;
use std::net::{IpAddr, TcpStream};
use std::sync::Arc;
use std::thread;
use tracing::{info, warn};
use proto::data::config::ClientConfig;
use proto::data::state::{PollError, State};
use proto::packets::packet::HeaderPacket;
use crate::network::packets::server::handle_server_packet;

pub fn connect(ip: IpAddr, port: u16, client_state: Arc<State<ClientConfig>>) -> Result<TcpStream, Box<dyn Error>> {
    let stream = TcpStream::connect((ip, port))?;

    let client_state = client_state.clone();
    let stream_reader = stream.try_clone()?;
    thread::spawn(move || {
        handle_connection(stream_reader, client_state);
    });

    Ok(stream)
}

pub fn handle_connection(mut stream: TcpStream, client_state: Arc<State<ClientConfig>>) {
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
        match client_state.poll_packet(&mut stream, &mut buffer, &mut packet, &mut packet_sequence) {
            Ok(data) => {
                handle_server_packet(&mut stream, packet.id, data, &client_state);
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