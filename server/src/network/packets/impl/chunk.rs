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
use rand::RngExt;
use rand::prelude::StdRng;
use std::io::Read;
use std::sync::Arc;
use xxhash_rust::xxh3::{Xxh3, xxh3_64};

impl PacketHandler for ChunkPacket {
    fn handle(
        connection: &mut Connection,
        data: Vec<u8>,
        state: &Arc<State<ServerConfig>>,
        server_database: &Arc<RwLock<UpserveDatabase>>,
    ) -> Result<(), GenericError> {
        let chunk: ChunkPacket = bitcode::decode(&data)?;

        if chunk.data.len() > CHUNK_SIZE as usize {
            return Err(UploadError::ChunkSizeUnexpected)?;
        }

        let database = server_database.read();

        let Some(content) = database.content.get_by_key(chunk.key) else {
            return Err(UploadError::BadKey(chunk.key))?;
        };

        let total_chunks =
            u32::try_from(content.chunks.len()).map_err(|_| UploadError::Corruption)?;

        let expected_size = match chunk.id {
            u32::MAX => 0,
            _ => {
                let id_chunks = total_chunks.checked_sub(1).ok_or(UploadError::Corruption)?;

                match chunk.id == id_chunks {
                    true => {
                        let size_remainder = content
                            .size
                            .checked_rem(CHUNK_SIZE)
                            .ok_or(UploadError::Corruption)?;

                        match size_remainder {
                            0 => CHUNK_SIZE as usize,
                            _ => usize::try_from(size_remainder)
                                .map_err(|_| UploadError::Corruption)?,
                        }
                    }
                    false => CHUNK_SIZE as usize,
                }
            }
        };

        if chunk.data.len() != expected_size {
            return Err(UploadError::ChunkSizeUnexpected)?;
        }

        let content_id = content.id.clone();

        let upload_delta = Utc::now().timestamp_millis() - content.upload_date;

        const BASE_TIMEOUT: i64 = 15_000;

        let content_size = content.size.saturating_div(1_000_000) as i64;

        let upload_timeout = BASE_TIMEOUT
            .checked_add(
                content_size.saturating_mul(state.config.upload.time_per_mb.as_millis() as i64),
            )
            .ok_or(UploadError::Corruption)?
            .min(state.config.upload.max_timeout.as_millis() as i64);

        if upload_delta >= upload_timeout {
            return Err(UploadError::Timeout)?;
        }

        if chunk.id >= total_chunks {
            if chunk.data.is_empty() {
                let mut file = database
                    .get_media(&content.id)
                    .map_err(UploadError::FetchFailure)?;

                let mut buffer = vec![0u8; CHUNK_SIZE as usize];
                let mut hasher = Xxh3::new();
                loop {
                    let Ok(length) = file.read(&mut buffer) else {
                        return Err(UploadError::Corruption)?;
                    };

                    if length == 0 {
                        break;
                    };

                    hasher.update(&buffer[..length]);
                }
                drop(file);

                let computed_hash = hasher.digest128();
                let content_hash = content.hash.clone();

                drop(database);
                let mut database = server_database.write();

                if content_hash != computed_hash {
                    database.content.remove_by_id(&content_id);
                    database
                        .delete_media(&content_id)
                        .map_err(UploadError::DeletionFailure)?;

                    return Err(UploadError::Hash(computed_hash, content_hash))?;
                }

                let Some(content) = database.content.get_by_id_mut(&content_id) else {
                    return Err(UploadError::Corruption)?;
                };

                let mut rand: StdRng = rand::make_rng();
                content.key = rand.random();

                connection.send_packet(state, MessagePacket::ok())?;

                return Ok(());
            }

            return Err(UploadError::ChunkMismatch(total_chunks, chunk.id))?;
        }

        let chunk_id = usize::try_from(chunk.id).map_err(|_| UploadError::Corruption)?;

        let Some(chunk_hash) = content.chunks.get(chunk_id) else {
            return Err(UploadError::Corruption)?;
        };

        let computed_hash = xxh3_64(&chunk.data);
        if *chunk_hash != computed_hash {
            return Err(UploadError::CorruptChunk(*chunk_hash, computed_hash))?;
        }

        let content_size = content.size.clone();

        if chunk.id == 0 {
            drop(database);
            let mut database = server_database.write();

            let Some(content) = database.content.get_by_id_mut(&content_id) else {
                return Err(UploadError::Corruption)?;
            };

            if content.r#type.is_some() || content.mime.is_some() {
                return Err(UploadError::MimeAlreadyComputed)?;
            }

            let mime = infer::get(&chunk.data);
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
        }

        let database = server_database.read();

        let offset = (chunk.id as u64)
            .checked_mul(CHUNK_SIZE)
            .ok_or(UploadError::Corruption)?;

        let end_size = offset
            .checked_add(chunk.data.len() as u64)
            .ok_or(UploadError::Corruption)?;

        if end_size > content_size {
            return Err(UploadError::ChunkSizeUnexpected)?;
        }

        database
            .save_media_chunk(&content_id, offset, chunk.data)
            .map_err(UploadError::ChunkFailure)?;

        connection.send_packet(state, MessagePacket::ok())?;

        Ok(())
    }
}
