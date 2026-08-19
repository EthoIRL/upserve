use std::sync::Arc;
use parking_lot::RwLock;
use tracing::info;
use xxhash_rust::xxh3::xxh3_64;
use proto::data::config::ServerConfig;
use proto::data::state::{Connection, State};
use proto::network::r#impl::response::GenericResponsePacket;
use proto::network::r#impl::upload::UploadPacket;
use crate::data::database::{Content, UpserveDatabase};
use crate::network::packets::client::PacketHandler;
use crate::network::packets::error::{GenericError, UploadError};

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
