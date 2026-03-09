use std::net::TcpStream;
use std::sync::{Arc, RwLock};
use tracing::{error, info, warn};
use xxhash_rust::xxh3::xxh3_64;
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

    if upload_packet.chunk == 0 {
        if let Ok(database) = server_database.read() {
            if database.meta_data.contains_key(&upload_packet.meta_data.id) {
                warn!("File id requested is already taken!");

                // TODO: How should we handle this case?
                // A. Shutdown the stream
                // B. Send a Ack Packet before the next chunk will be accepted
                // C. Allow the client to request a unique id from the server
            }
        }
    }

    if let Ok(mut database) = server_database.write() {
        if !database.meta_data.contains_key(&upload_packet.meta_data.id) {
            database.meta_data.insert(upload_packet.meta_data.id.clone(), upload_packet.meta_data.clone());
        }

        let chunks = database.data
            .entry(upload_packet.meta_data.id)
            .or_insert_with(|| {
                let mut vec: Vec<Vec<u8>> = Vec::with_capacity(upload_packet.total_chunks as usize);
                vec.resize(upload_packet.total_chunks as usize, Vec::with_capacity(upload_packet.chunk_data.len()));

                vec
            });

        warn!("Total Chunks: {}", chunks.len());

        if upload_packet.chunk as usize > chunks.len() {
            warn!("Corrupted or invalid max chunks needed! (Server: {}+1, Client: {})", chunks.len(), upload_packet.chunk);
            return;
        }

        let requested_chunk = match chunks.get_mut(upload_packet.chunk as usize) {
            None => {
                error!("Failed to retrieve requested chunk (File Chunks: {})", chunks.len());
                return;
            }
            Some(chunk) => chunk
        };

        let chunk_data_hash = xxh3_64(&upload_packet.chunk_data);

        if chunk_data_hash != upload_packet.chunk_hash {
            error!("Chunk data hash mismatch!");
            return;
        }

        *requested_chunk = upload_packet.chunk_data;
    }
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