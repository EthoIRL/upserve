use std::net::TcpStream;
use std::sync::{Arc, RwLock};
use tracing::{error, info, warn};
use xxhash_rust::xxh3::xxh3_64;
use proto::data::config::ServerConfig;
use proto::data::state::State;
use proto::packets::generic::{ContentMetadata, DeletePacket, GenericPacket, GenericResponsePacket, ListPacket, ResponseType, UploadPacket};
use crate::data::database::{Content, UpserveDatabase};

pub fn handle_client_packet(stream: &mut TcpStream, id: u8, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>, packet_sequence: &mut u64) {
    match stream.peer_addr() {
        Ok(addr) => {
            info!("[{}:{}] Client requested packet [{}]", addr.ip(), addr.port(), id);
        }
        Err(err) => {
            warn!("Failed to retrieve peer address! Requested packet [{}]", id);
            error!("{}", err);
            return;
        }
    }

    let response = match id {
        ListPacket::ID => handle_list(stream, data, &state, server_database, packet_sequence),
        UploadPacket::ID => handle_upload(stream, data, &state, server_database, packet_sequence),
        DeletePacket::ID => handle_delete(stream, data, &state, server_database, packet_sequence),
        id => {
            Err(format!("Received unknown packet from client! (ID: {})", id))
        }
    };

    if let Err(err) = response {
        match stream.peer_addr() {
            Ok(addr) => {
                warn!("[{}:{}] {}", addr.ip(), addr.port(), err);
            }
            Err(_) => {
                error!("Failed to retrieve peer address! Requested packet [{}]", id);
                error!("Failed to handle [{}]: {}", id, err);
            }
        }

        let error_response = GenericResponsePacket {
            r#type: ResponseType::ERROR,
            message: err
        };

        if let Err(err) = state.send_packet(stream, GenericResponsePacket::ID, bitcode::encode(&error_response), packet_sequence) {
            warn!("Failed to send generic response packet! ({})", err);
        };
    }
}

pub fn handle_list(stream: &mut TcpStream, _: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>, packet_sequence: &mut u64) -> Result<(), String> {
    let Ok(database) = server_database.read() else {
        return Err(String::from("Failed to obtain read access to database, during list request!"));
    };

    let meta_data: Vec<ContentMetadata> = database.content
        .iter()
        .map(|(_, data)| data.meta_data.clone())
        .collect();

    let list_packet = ListPacket {
        meta_data,
    };

    if let Err(err) = state.send_packet(stream, ListPacket::ID, bitcode::encode(&list_packet), packet_sequence) {
        return Err(format!("Failed to send list packet! ({})", err));
    };

    Ok(())
}

pub fn handle_upload(stream: &mut TcpStream, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>, packet_sequence: &mut u64) -> Result<(), String> {
    let upload_packet: UploadPacket = match bitcode::decode::<UploadPacket>(&data) {
        Ok(upload_packet) => upload_packet,
        Err(err) => {
            return Err(format!("Failed to decode incoming upload packet! ({})", err));
        }
    };

    let Ok(mut database) = server_database.write() else {
        return Err(String::from("Failed to obtain write access to the internal database!"));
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
        return Err(String::from("Upload requested to use an already claimed and duplicated id!"));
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
        return Err(format!("Corrupted or invalid max chunks needed! (Server: {}+1, Client: {})", chunks.len(), upload_packet.chunk));
    }

    let requested_chunk = match chunks.get_mut(upload_packet.chunk as usize) {
        None => {
            return Err(format!("Failed to retrieve requested chunk (File Chunks: {})", chunks.len()));
        }
        Some(chunk) => chunk
    };

    let chunk_data_hash = xxh3_64(&upload_packet.chunk_data);

    if chunk_data_hash != upload_packet.chunk_hash {
        return Err(format!("Chunk data hash remote mismatch {} != {}", chunk_data_hash, upload_packet.chunk_hash));
    }

    *requested_chunk = upload_packet.chunk_data;

    if upload_packet.total_chunks == (upload_packet.chunk + 1) {
        info!("Computing end of file chunk validation response");
        let full_file_hash: u64 = xxh3_64(&chunks.concat());

        let response = match database.content.get(&upload_id) {
            None => {
                GenericResponsePacket {
                    r#type: ResponseType::ERROR,
                    message: String::from("Failed to retrieve upload files during validation phase!")
                }
            }
            Some(content) => {
                match full_file_hash == content.file_hash {
                    true => {
                        GenericResponsePacket {
                            r#type: ResponseType::OK,
                            message: String::new()
                        }
                    }
                    false => {
                        GenericResponsePacket {
                            r#type: ResponseType::ERROR,
                            message: String::from("File does not match final hash validation, try reuploading")
                        }
                    }
                }
            }
        };
        
        if response.r#type == ResponseType::ERROR {
            database.content.remove(&upload_id);
            database.data.remove(&upload_id);
        }

        if let Err(err) = state.send_packet(stream, GenericResponsePacket::ID, bitcode::encode(&response), packet_sequence) {
            return Err(format!("Failed to send generic response packet! ({})", err));
        };
    }

    Ok(())
}

pub fn handle_delete(stream: &mut TcpStream, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>, packet_sequence: &mut u64) -> Result<(), String> {
    let delete_packet: DeletePacket = match bitcode::decode::<DeletePacket>(&data) {
        Ok(delete_packet) => delete_packet,
        Err(err) => {
            return Err(format!("Failed to decode delte packet ({})", err));
        }
    };

    let Ok(mut server_database) = server_database.write() else {
        return Err(String::from("Failed to obtain write access to the internal database!"));
    };

    if !server_database.content.contains_key(&delete_packet.id) || !server_database.data.contains_key(&delete_packet.id) {
        return Err(String::from("Could not find id associated with any data"));
    }

    server_database.content.remove(&delete_packet.id);
    server_database.data.remove(&delete_packet.id);

    let response = GenericResponsePacket {
        r#type: ResponseType::OK,
        message: String::new()
    };

    if let Err(err) = state.send_packet(stream, GenericResponsePacket::ID, bitcode::encode(&response), packet_sequence) {
        return Err(format!("Failed to send generic response packet! ({})", err));
    };

    Ok(())
}