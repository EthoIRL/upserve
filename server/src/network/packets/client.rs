use std::net::TcpStream;
use std::sync::{Arc, RwLock};
use tracing::{error, info, warn};
use xxhash_rust::xxh3::xxh3_64;
use proto::data::config::ServerConfig;
use proto::data::state::State;
use proto::packets::generic::{ContentMetadata, DeletePacket, GenericPacket, GenericResponsePacket, ListPacket, ResponseType, UploadPacket};
use crate::data::database::{Content, UpserveDatabase};

pub fn handle_client_packet(stream: &mut TcpStream, id: u8, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>, packet_sequence: &mut u64) {
    match id {
        ListPacket::ID => handle_list(stream, data, &state, server_database, packet_sequence),
        UploadPacket::ID => handle_upload(stream, data, &state, server_database, packet_sequence),
        DeletePacket::ID => handle_delete(stream, data, &state, server_database, packet_sequence),
        id => {
            warn!("Received unknown packet from client! (ID: {})", id);
            return;
        }
    }
}

pub fn handle_list(stream: &mut TcpStream, _: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>, packet_sequence: &mut u64) {
    let Ok(database) = server_database.read() else {
        warn!("Failed to obtain read access to database, during list request!");
        return;
    };

    let meta_data: Vec<ContentMetadata> = database.content
        .iter()
        .map(|(_, data)| data.meta_data.clone())
        .collect();

    let list_packet = ListPacket {
        meta_data,
    };

    if let Err(err) = state.send_packet(stream, ListPacket::ID, bitcode::encode(&list_packet), packet_sequence) {
        warn!("Failed to send list packet! ({})", err);
    };
}

pub fn handle_upload(stream: &mut TcpStream, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>, packet_sequence: &mut u64) {
    let upload_packet: UploadPacket = match bitcode::decode::<UploadPacket>(&data) {
        Ok(upload_packet) => upload_packet,
        Err(err) => {
            warn!("Failed to decode list packet ({})", err);
            return;
        }
    };

    let Ok(mut database) = server_database.write() else {
        warn!("Failed to obtain write access to the internal database!");
        return;
    };

    let upload_id = upload_packet.meta_data.id.clone();

    let mut duplicate = false;

    if upload_packet.chunk == 0 {
        duplicate = database.content.contains_key(&upload_id);

        info!("Incoming upload: [{}]", upload_id)
    }

    if let Some(content_entry) = database.content.get(&upload_id) {
        if content_entry.file_hash != upload_packet.file_hash {
            duplicate = true;
        }
    }

    if duplicate {
        let response = GenericResponsePacket {
            r#type: ResponseType::ERROR,
            message: "Cannot upload duplicated ID, please choose or generate a new one!".to_string(),
        };

        if let Err(err) = state.send_packet(stream, GenericResponsePacket::ID, bitcode::encode(&response), packet_sequence) {
            warn!("Failed to send generic response packet! ({})", err);
        };

        return;
    }

    if !database.content.contains_key(&upload_id) {
        let content = Content {
            meta_data: upload_packet.meta_data.clone(),
            file_hash: upload_packet.file_hash,
            total_chunks: upload_packet.total_chunks,
        };

        database.content.insert(upload_id.clone(), content);
    }

    let chunks = database.data
        .entry(upload_id)
        .or_insert_with(|| {
            let mut vec: Vec<Vec<u8>> = Vec::with_capacity(upload_packet.total_chunks as usize);
            vec.resize(upload_packet.total_chunks as usize, Vec::with_capacity(upload_packet.chunk_data.len()));

            vec
        });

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

    if upload_packet.total_chunks == (upload_packet.chunk + 1) {
        info!("Sending end of chunk receiving validation response");
        let response = GenericResponsePacket {
            r#type: ResponseType::OK,
            message: String::new()
        };

        if let Err(err) = state.send_packet(stream, GenericResponsePacket::ID, bitcode::encode(&response), packet_sequence) {
            warn!("Failed to send generic response packet! ({})", err);
        };
    }
}

pub fn handle_delete(stream: &mut TcpStream, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>, packet_sequence: &mut u64) {
    let delete_packet: DeletePacket = match bitcode::decode::<DeletePacket>(&data) {
        Ok(delete_packet) => delete_packet,
        Err(err) => {
            warn!("Failed to decode list packet ({})", err);
            return;
        }
    };

    let peer_address = match stream.peer_addr() {
        Ok(addr) => addr.ip(),
        Err(err) => {
            warn!("Failed to get peer_addr, closing connection. ({})", err);
            return
        },
    };

    info!("Incoming deletion request [{}]: [{}]", peer_address, delete_packet.id);

    let Ok(mut server_database) = server_database.write() else {
        warn!("Failed to obtain write access to the internal database!");
        return;
    };

    if !server_database.content.contains_key(&delete_packet.id) || !server_database.data.contains_key(&delete_packet.id) {
        warn!("Could not find id associated with any data");
        return;
    }

    server_database.content.remove(&delete_packet.id);
    server_database.data.remove(&delete_packet.id);

    let response = GenericResponsePacket {
        r#type: ResponseType::OK,
        message: String::new()
    };

    if let Err(err) = state.send_packet(stream, GenericResponsePacket::ID, bitcode::encode(&response), packet_sequence) {
        warn!("Failed to send generic response packet! ({})", err);
    };
}