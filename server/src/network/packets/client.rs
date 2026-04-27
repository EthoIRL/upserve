use std::net::{SocketAddr, TcpStream};
use std::sync::{Arc, RwLock};
use tracing::{info, warn};
use xxhash_rust::xxh3::xxh3_64;
use proto::data::config::ServerConfig;
use proto::data::state::State;
use proto::packets::generic::{ContentMetadata, DeletePacket, GenericPacket, GenericResponsePacket, ListPacket, ResponseType, UploadPacket};
use crate::data::database::{Content, UpserveDatabase};
use crate::network::packets::error::{DeleteError, GenericError, UploadError};

pub fn handle_client_packet(stream: &mut TcpStream, peer_address: SocketAddr, id: u8, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>, packet_sequence: &mut u64) {
    info!("[{}:{}] Client requested packet [{}]", peer_address.ip(), peer_address.port(), id);

    let response = match id {
        ListPacket::ID => handle_list(stream, data, &state, server_database, packet_sequence),
        UploadPacket::ID => handle_upload(stream, data, &state, server_database, packet_sequence),
        DeletePacket::ID => handle_delete(stream, data, &state, server_database, packet_sequence),
        id => Err(GenericError::Unknown(id))
    };

    if let Err(err) = response {
        warn!("[{}:{}] {}", peer_address.ip(), peer_address.port(), err);

        if let Err(err) = state.send_packet(GenericResponsePacket::error(err.to_string()), stream, packet_sequence) {
            warn!("Failed to send generic response packet! ({})", err);
        };
    }
}

pub fn handle_list(stream: &mut TcpStream, _: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>, packet_sequence: &mut u64) -> Result<(), GenericError> {
    let database = server_database.read()?;

    let meta_data: Vec<ContentMetadata> = database.content
        .iter()
        .map(|(_, data)| data.meta_data.clone())
        .collect();

    state.send_packet(ListPacket::new(meta_data), stream, packet_sequence)?;

    Ok(())
}

pub fn handle_upload(stream: &mut TcpStream, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>, packet_sequence: &mut u64) -> Result<(), GenericError> {
    let upload_packet: UploadPacket = bitcode::decode(&data)?;

    let mut database = server_database.write()?;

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
        return Err(UploadError::Duplicate)?;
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
        .entry(upload_id.clone())
        .or_insert_with(|| {
            let mut vec: Vec<Vec<u8>> = Vec::with_capacity(upload_packet.total_chunks as usize);
            vec.resize(upload_packet.total_chunks as usize, Vec::with_capacity(upload_packet.chunk_data.len()));

            vec
        });

    if upload_packet.chunk as usize >= chunks.len() {
        return Err(UploadError::ChunkMismatch(chunks.len(), upload_packet.chunk))?;
    }

    let requested_chunk = match chunks.get_mut(upload_packet.chunk as usize) {
        None => return Err(UploadError::ChunkIndex(chunks.len(), upload_packet.chunk))?,
        Some(chunk) => chunk
    };

    let chunk_data_hash = xxh3_64(&upload_packet.chunk_data);

    if chunk_data_hash != upload_packet.chunk_hash {
        return Err(UploadError::CorruptChunk(chunk_data_hash, upload_packet.chunk_hash))?;
    }

    *requested_chunk = upload_packet.chunk_data;

    if upload_packet.total_chunks == (upload_packet.chunk + 1) {
        info!("Computing end of file chunk validation response");
        let full_file_hash: u64 = xxh3_64(&chunks.concat());

        let response = match database.content.get(&upload_id) {
            None => return Err(UploadError::Corruption)?,
            Some(content) => {
                let client_hash = content.file_hash.clone();
                
                match full_file_hash == client_hash {
                    true => {
                        GenericResponsePacket {
                            r#type: ResponseType::OK,
                            message: String::new()
                        }
                    }
                    false => {
                        database.content.remove(&upload_id);
                        database.data.remove(&upload_id);

                        return Err(UploadError::Hash(full_file_hash, client_hash))?;
                    }
                }
            }
        };
        
        state.send_packet(response, stream, packet_sequence)?;
    }

    Ok(())
}

pub fn handle_delete(stream: &mut TcpStream, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>, packet_sequence: &mut u64) -> Result<(), GenericError> {
    let delete_packet: DeletePacket = bitcode::decode(&data)?;

    let mut database = server_database.write()?;

    if !database.content.contains_key(&delete_packet.id) || !database.data.contains_key(&delete_packet.id) {
        return Err(DeleteError::Id)?;
    }

    database.content.remove(&delete_packet.id);
    database.data.remove(&delete_packet.id);

    state.send_packet(GenericResponsePacket::ok(), stream, packet_sequence)?;

    Ok(())
}