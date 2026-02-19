use std::net::TcpStream;
use std::sync::{Arc, RwLock};
use tracing::{info, warn};
use proto::data::config::ServerConfig;
use proto::data::state::State;
use proto::packets::generic::{ContentMetadata, DeletePacket, GenericPacket, ListPacket, UploadPacket};
use proto::packets::packet::HeaderPacket;
use crate::data::database::UpserveDatabase;

pub fn handle_client_packet(stream: &mut TcpStream, id: u8, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>) {
    info!("Client requested packet: {id}");
    
    match id {
        ListPacket::ID => handle_list(stream, data, &state, server_database),
        UploadPacket::ID => handle_upload(stream, data, &state, server_database),
        DeletePacket::ID => handle_delete(stream, data, &state, server_database),
        id => {
            warn!("Received unknown packet from client! (ID: {})", id);
            return;
        }
    }
}

pub fn handle_list(stream: &mut TcpStream, _: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>) {
    if let Ok(database) = server_database.read() {
        let meta_data: Vec<ContentMetadata> = database.meta_data
            .iter()
            .map(|(id, data)| data.clone())
            .collect();

        let list_packet = ListPacket {
            meta_data,
        };
    }
}

pub fn handle_upload(stream: &mut TcpStream, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>) {
    let upload_packet: UploadPacket = match bitcode::decode::<UploadPacket>(&data) {
        Ok(upload_packet) => upload_packet,
        Err(err) => {
            warn!("Failed to decode list packet ({})", err);
            return;
        }
    };
    
}

pub fn handle_delete(stream: &mut TcpStream, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>) {
    let delete_packet: DeletePacket = match bitcode::decode::<DeletePacket>(&data) {
        Ok(delete_packet) => delete_packet,
        Err(err) => {
            warn!("Failed to decode list packet ({})", err);
            return;
        }
    };
}