use std::net::TcpStream;
use std::sync::Arc;
use tracing::warn;
use proto::data::config::ClientConfig;
use proto::data::state::State;
use proto::packets::generic::{DeletePacket, GenericPacket, ListPacket, UploadPacket};

pub fn handle_server_packet(stream: &mut TcpStream, id: u8, data: &Vec<u8>, state: &Arc<State<ClientConfig>>) {
    match id {
        ListPacket::ID => handle_list_packet(stream, data, &state),
        UploadPacket::ID => handle_upload_packet(stream, data, &state),
        DeletePacket::ID => handle_delete_packet(stream, data, &state),
        id => {
            warn!("Received unknown packet from client! (ID: {})", id);
            return;
        }
    }
}

pub fn handle_list_packet(stream: &mut TcpStream, data: &Vec<u8>, state: &Arc<State<ClientConfig>>) {
    let list_packet: ListPacket = match bitcode::decode::<ListPacket>(data) {
        Ok(list_packet) => list_packet,
        Err(err) => {
            warn!("Failed to decode list packet ({})", err);
            return;
        }
    };
}

pub fn handle_upload_packet(stream: &mut TcpStream, data: &Vec<u8>, state: &Arc<State<ClientConfig>>) {
    let upload_packet: UploadPacket = match bitcode::decode::<UploadPacket>(data) {
        Ok(upload_packet) => upload_packet,
        Err(err) => {
            warn!("Failed to decode list packet ({})", err);
            return;
        }
    };
}

pub fn handle_delete_packet(stream: &mut TcpStream, data: &Vec<u8>, state: &Arc<State<ClientConfig>>) {
    let delete_packet: DeletePacket = match bitcode::decode::<DeletePacket>(data) {
        Ok(delete_packet) => delete_packet,
        Err(err) => {
            warn!("Failed to decode list packet ({})", err);
            return;
        }
    };
}