use std::net::SocketAddr;
use std::sync::Arc;
use parking_lot::RwLock;
use tracing::{info, warn};
use xxhash_rust::xxh3::xxh3_64;
use proto::data::config::ServerConfig;
use proto::data::content::ContentMetadata;
use proto::data::state::{Connection, State};
use proto::network::packet::PacketInfo;
use proto::network::r#impl::delete::DeletePacket;
use proto::network::r#impl::list::ListPacket;
use proto::network::r#impl::response::GenericResponsePacket;
use proto::network::r#impl::upload::UploadPacket;
use crate::data::database::{Content, UpserveDatabase};
use crate::network::packets::error::{DeleteError, GenericError, UploadError};

pub trait PacketHandler {
    fn handle(connection: &mut Connection, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>) -> Result<(), GenericError>;
}

pub fn handle_client_packet(connection: &mut Connection, peer_address: SocketAddr, id: u8, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>) {
    // info!("[{}:{}] Client requested packet [{}]", peer_address.ip(), peer_address.port(), id);

    let response = match id {
        ListPacket::ID => ListPacket::handle(connection, data, state, server_database),
        UploadPacket::ID => UploadPacket::handle(connection, data, state, server_database),
        DeletePacket::ID => DeletePacket::handle(connection, data, state, server_database),
        _ => Err(GenericError::Unknown(id))
    };

    if let Err(err) = response {
        warn!("[{}:{}] {}", peer_address.ip(), peer_address.port(), err);

        if let Err(err) = connection.send_packet(state, GenericResponsePacket::error(err.to_string())) {
            warn!("Failed to send generic response packet! ({})", err);
        };
    }
}

impl PacketHandler for ListPacket {
    fn handle(connection: &mut Connection, _: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>) -> Result<(), GenericError> {
        let meta_data: Vec<ContentMetadata> = server_database.read()
            .content
            .values()
            .map(|data| data.meta_data.clone())
            .collect();

        connection.send_packet(state, ListPacket::new(meta_data))?;
        
        Ok(())
    }
}

impl PacketHandler for UploadPacket {
    fn handle(connection: &mut Connection, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>) -> Result<(), GenericError> {
        let upload_packet: UploadPacket = bitcode::decode(&data)?;
        let mut database = server_database.write();

        let upload_id = upload_packet.meta_data.id.clone();

        if upload_packet.chunk == 0 {
            info!("Incoming upload: [{}]", upload_id)
        }

        if let Some(content_entry) = database.content.get(&upload_id) {
            if content_entry.file_hash != upload_packet.file_hash || upload_packet.chunk == 0 {
                return Err(UploadError::Duplicate.into());
            }
        }

        let content = database.content.entry(upload_id.clone()).or_insert_with(|| Content {
            meta_data: upload_packet.meta_data.clone(),
            file_hash: upload_packet.file_hash,
            total_chunks: upload_packet.total_chunks,
        });

        if let Some(max_size_mb) = state.config.max_file_mb {
            let max_size: u64 = max_size_mb.saturating_mul(1_000_000);
            let file_size = (upload_packet.chunk_data.len() as u64).saturating_mul(content.total_chunks as u64);

            if file_size > max_size {
                return Err(UploadError::TooBig(max_size_mb).into())
            }
        }

        if upload_packet.chunk >= content.total_chunks {
            return Err(UploadError::ChunkMismatch(content.total_chunks, upload_packet.chunk).into());
        }

        let chunk_hash = xxh3_64(&upload_packet.chunk_data);
        if chunk_hash != upload_packet.chunk_hash {
            return Err(UploadError::CorruptChunk(chunk_hash, upload_packet.chunk_hash).into());
        }

        let offset = upload_packet.chunk.wrapping_mul(upload_packet.chunk_data.len() as u32) as u64;

        database.save_media_chunk(&upload_id, offset, upload_packet.chunk_data)
            .map_err(UploadError::ChunkFailure)?;

        if upload_packet.total_chunks == (upload_packet.chunk + 1) {
            info!("Computing end of file chunk validation response");

            let data = database.get_media(&upload_id)
                .map_err(UploadError::FetchFailure)?;

            let file_hash = xxh3_64(&data);

            let content = database.content.get(&upload_id)
                .ok_or(UploadError::Corruption)?;

            let content_hash = content.file_hash;

            if file_hash != content_hash {
                database.content.remove(&upload_id);
                database.delete_media(&upload_id)
                    .map_err(UploadError::DeletionFailure)?;

                return Err(UploadError::Hash(file_hash, content_hash).into());
            }
        }

        connection.send_packet(state, GenericResponsePacket::ok())?;

        Ok(())
    }
}

impl PacketHandler for DeletePacket {
    fn handle(connection: &mut Connection, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>) -> Result<(), GenericError> {
        let delete_packet: DeletePacket = bitcode::decode(&data)?;

        let mut database = server_database.write();

        if !database.content.contains_key(&delete_packet.id) {
            return Err(DeleteError::Id.into());
        }

        database.content.remove(&delete_packet.id);
        database.delete_media(&delete_packet.id)
            .map_err(DeleteError::DeletionFailure)?;

        connection.send_packet(state, GenericResponsePacket::ok())?;

        Ok(())
    }
}