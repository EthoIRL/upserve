use std::io::Read;
use crate::data::config::ServerConfig;
use crate::data::content::ContentType;
use crate::data::database::UpserveDatabase;
use crate::network::packets::client::PacketHandler;
use crate::network::packets::error::{GenericError, UploadError};
use chrono::Utc;
use infer::MatcherType;
use parking_lot::RwLock;
use proto::CHUNK_SIZE;
use proto::data::state::{Connection, State};
use proto::network::r#impl::chunk::ChunkPacket;
use proto::network::r#impl::message::MessagePacket;
use std::sync::Arc;
use tracing::info;
use xxhash_rust::xxh3::{xxh3_64, Xxh3};

impl PacketHandler for ChunkPacket {
    fn handle(
        connection: &mut Connection,
        data: Vec<u8>,
        state: &Arc<State<ServerConfig>>,
        server_database: &Arc<RwLock<UpserveDatabase>>,
    ) -> Result<(), GenericError> {
        let chunk: ChunkPacket = bitcode::decode(&data)?;
        let mut database = server_database.write();

        let Some(content) = database.content.get_by_key(chunk.key) else {
            return Err(GenericError::Upload(UploadError::Corruption)); // TODO: New error
        };

        let content = content.clone();

        let upload_delta = Utc::now().timestamp_millis() - content.upload_date;

        const BASE_TIMEOUT: i64 = 15_000;

        let content_size = content.size.saturating_div(1_000_000) as i64;

        let upload_timeout = (BASE_TIMEOUT
            + content_size * state.config.upload.time_per_mb.as_millis() as i64)
            .min(state.config.upload.max_timeout.as_millis() as i64);

        if upload_delta >= upload_timeout {
            return Err(GenericError::Upload(UploadError::Corruption)); // TODO: New error
        }

        let total_chunks = content.chunks.len().try_into().unwrap_or(u32::MAX);

        if chunk.id >= total_chunks {
            if chunk.data.is_empty() {
                info!("Computing end of file chunk validation response");

                let mut file = database
                    .get_media(&content.id.clone())
                    .map_err(UploadError::FetchFailure)?;

                let mut buffer = vec![0u8; CHUNK_SIZE as usize];
                let mut hasher = Xxh3::new();
                loop {
                    let Ok(length) = file.read(&mut buffer) else {
                        return Err(GenericError::Upload(UploadError::Corruption)); // TODO: New error
                    };
                    
                    if length == 0 {
                        break;
                    };
                    
                    hasher.update(&buffer[..length]);
                }

                let computed_hash = hasher.digest128();

                if content.hash != computed_hash {
                    info!("Final validation failure");

                    database.content.remove_by_id(&content.id);
                    database
                        .delete_media(&content.id)
                        .map_err(UploadError::DeletionFailure)?;

                    return Err(UploadError::Hash(computed_hash, content.hash).into());
                }

                let Some(content) = database.content.get_by_id_mut(&content.id) else {
                    return Err(GenericError::Upload(UploadError::Corruption)); // TODO: New error
                };

                let mime = infer::get(&data);
                content.r#type = Some(match mime {
                    None => ContentType::Other,
                    Some(r#type) => match r#type.matcher_type() {
                        MatcherType::Audio => ContentType::Audio,
                        MatcherType::Image => ContentType::Image,
                        MatcherType::Text => ContentType::Text,
                        MatcherType::Video => ContentType::Video,
                        _ => ContentType::Other,
                    },
                });

                content.mime = Some(
                    mime.map(|mime| mime.to_string())
                        .unwrap_or("application/octet-stream".to_string()),
                );

                info!("Final validation success");

                connection.send_packet(state, MessagePacket::ok())?;

                return Ok(());
            }

            return Err(UploadError::ChunkMismatch(total_chunks, chunk.id).into());
        }

        let chunk_id = chunk.id.try_into().unwrap_or(usize::MAX);

        let Some(chunk_hash) = content.chunks.get(chunk_id) else {
            return Err(GenericError::Upload(UploadError::Corruption)); // TODO: New error
        };

        let computed_hash = xxh3_64(&chunk.data);
        if *chunk_hash != computed_hash {
            return Err(UploadError::CorruptChunk(*chunk_hash, computed_hash).into());
        }

        let offset = chunk.id.wrapping_mul(CHUNK_SIZE as u32) as u64;
        database
            .save_media_chunk(&content.id, offset, chunk.data)
            .map_err(UploadError::ChunkFailure)?;

        connection.send_packet(state, MessagePacket::ok())?;

        Ok(())
    }
}
