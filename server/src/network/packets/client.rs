use std::net::TcpStream;
use std::sync::{Arc, RwLock};
use tracing::{info, warn};
use proto::data::config::ServerConfig;
use proto::data::state::State;
use proto::packets::generic::{ContentMetadata, DeletePacket, GenericPacket, ListPacket, UploadPacket};
use proto::packets::packet::HeaderPacket;
use crate::data::database::UpserveDatabase;

pub fn handle_client_packet(stream: &mut TcpStream, id: u8, data: &Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>) {
    info!("Client requested packet: {id}");
    
    match id {
        ListPacket::ID => handle_list_packet(stream, data, &state, server_database),
        UploadPacket::ID => handle_upload_packet(stream, data, &state, server_database),
        DeletePacket::ID => handle_delete_packet(stream, data, &state, server_database),
        id => {
            warn!("Received unknown packet from client! (ID: {})", id);
            return;
        }
    }
}

pub fn handle_list_packet(stream: &mut TcpStream, _: &Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>) {
    if let Ok(database) = server_database.read() {
        let meta_data: Vec<ContentMetadata> = database.meta_data
            .iter()
            .map(|(id, data)| data.clone())
            .collect();

        let list_packet = ListPacket {
            meta_data,
        };
        
        let list_packet_encode = bitcode::encode(&list_packet);
        let packet = HeaderPacket::new(ListPacket::ID, state.generate_nonce(), list_packet_encode, state.generate_packet_sequence());
        
        if let Err(err) = packet.send(stream) {
            warn!("Failed to send list packet! ({})", err);
        }
    }
}

pub fn handle_upload_packet(stream: &mut TcpStream, data: &Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>) {
    let upload_packet: UploadPacket = match bitcode::decode::<UploadPacket>(data) {
        Ok(upload_packet) => upload_packet,
        Err(err) => {
            warn!("Failed to decode list packet ({})", err);
            return;
        }
    };
}

pub fn handle_delete_packet(stream: &mut TcpStream, data: &Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>) {
    let delete_packet: DeletePacket = match bitcode::decode::<DeletePacket>(data) {
        Ok(delete_packet) => delete_packet,
        Err(err) => {
            warn!("Failed to decode list packet ({})", err);
            return;
        }
    };
}