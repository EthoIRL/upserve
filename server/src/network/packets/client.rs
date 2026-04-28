use std::net::{SocketAddr, TcpStream};
use std::sync::{Arc, RwLock};
use tracing::{info, warn};
use xxhash_rust::xxh3::xxh3_64;
use proto::data::config::ServerConfig;
use proto::data::state::State;
use proto::packets::generic::{ContentMetadata, DeletePacket, GenericPacket, GenericResponsePacket, ListPacket, UploadPacket};
use crate::data::database::{Content, UpserveDatabase};
use crate::network::packets::error::{DeleteError, GenericError, UploadError};

pub fn handle_client_packet(stream: &mut TcpStream, peer_address: SocketAddr, id: u8, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>, packet_sequence: &mut u64) {
    info!("[{}:{}] Client requested packet [{}]", peer_address.ip(), peer_address.port(), id);

    let response = match id {
        ListPacket::ID => handle_list(stream, data, state, server_database, packet_sequence),
        UploadPacket::ID => handle_upload(stream, data, state, server_database, packet_sequence),
        DeletePacket::ID => handle_delete(stream, data, state, server_database, packet_sequence),
        _ => Err(GenericError::Unknown(id))
    };

    if let Err(err) = response {
        warn!("[{}:{}] {}", peer_address.ip(), peer_address.port(), err);

        if let Err(err) = state.send_packet(GenericResponsePacket::error(err.to_string()), stream, packet_sequence) {
            warn!("Failed to send generic response packet! ({})", err);
        };
    }
}

pub fn handle_list(stream: &mut TcpStream, _: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>, packet_sequence: &mut u64) -> Result<(), GenericError> {
    let meta_data: Vec<ContentMetadata> = server_database.read()?
        .content
        .values()
        .map(|data| data.meta_data.clone())
        .collect();

    state.send_packet(ListPacket::new(meta_data), stream, packet_sequence)?;

    Ok(())
}

pub fn handle_upload(stream: &mut TcpStream, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>, packet_sequence: &mut u64) -> Result<(), GenericError> {
    let upload_packet: UploadPacket = bitcode::decode(&data)?;
    let mut database = server_database.write()?;

    let upload_id = upload_packet.meta_data.id.clone();

    if upload_packet.chunk == 0 {
        info!("Incoming upload: [{}]", upload_id)
    }

    if let Some(content_entry) = database.content.get(&upload_id) {
        if content_entry.file_hash != upload_packet.file_hash || upload_packet.chunk == 0 {
            return Err(UploadError::Duplicate.into());
        }
    }

    database.content.entry(upload_id.clone()).or_insert_with(|| Content {
        meta_data: upload_packet.meta_data.clone(),
        file_hash: upload_packet.file_hash,
        total_chunks: upload_packet.total_chunks,
    });

    let chunks = database.data.entry(upload_id.clone()).or_insert_with(|| {
        vec![Vec::with_capacity(upload_packet.chunk_data.len()); upload_packet.total_chunks as usize]
    });

    let chunk_index = upload_packet.chunk as usize;
    if chunk_index >= chunks.len() {
        return Err(UploadError::ChunkMismatch(chunks.len(), upload_packet.chunk).into());
    }
    
    let chunk = &mut chunks[chunk_index];
    let chunk_hash = xxh3_64(&upload_packet.chunk_data);
    if chunk_hash != upload_packet.chunk_hash {
        return Err(UploadError::CorruptChunk(chunk_hash, upload_packet.chunk_hash).into());
    }

    *chunk = upload_packet.chunk_data;

    if upload_packet.total_chunks == (upload_packet.chunk + 1) {
        info!("Computing end of file chunk validation response");
        
        let file_hash = xxh3_64(&chunks.concat());
        
        let content = database.content.get(&upload_id)
            .ok_or(UploadError::Corruption)?;
        
        let content_hash = content.file_hash;

        if file_hash != content_hash {
            database.content.remove(&upload_id);
            database.data.remove(&upload_id);

            return Err(UploadError::Hash(file_hash, content_hash).into());
        }
        
        state.send_packet(GenericResponsePacket::ok(), stream, packet_sequence)?;
    }

    Ok(())
}

pub fn handle_delete(stream: &mut TcpStream, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>, packet_sequence: &mut u64) -> Result<(), GenericError> {
    let delete_packet: DeletePacket = bitcode::decode(&data)?;

    let mut database = server_database.write()?;

    if !database.content.contains_key(&delete_packet.id) || !database.data.contains_key(&delete_packet.id) {
        return Err(DeleteError::Id.into());
    }

    database.content.remove(&delete_packet.id);
    database.data.remove(&delete_packet.id);

    state.send_packet(GenericResponsePacket::ok(), stream, packet_sequence)?;

    Ok(())
}