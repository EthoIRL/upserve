use std::error::Error;
use std::net::{IpAddr, TcpStream};
use std::sync::Arc;
use std::thread;
use proto::data::config::ClientConfig;
use proto::data::state::State;
use crate::network::packets::server::handle_server_packet;

pub fn connect(ip: IpAddr, port: u16, client_state: Arc<State<ClientConfig>>) -> Result<TcpStream, Box<dyn Error>> {
    let stream = TcpStream::connect((ip, port))?;

    let client_state = client_state.clone();
    let stream_reader = stream.try_clone()?;
    thread::spawn(move || {
        client_state.generic_connection(stream_reader, |stream, id, data| {
            handle_server_packet(stream, id, data, &client_state);
        });
    });

    Ok(stream)
}