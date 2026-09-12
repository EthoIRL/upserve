use crate::data::config::ServerConfig;
use crate::data::content::Content;
use crate::data::database::UpserveDatabase;
use crate::network::packets::client::PacketHandler;
use crate::network::packets::error::{GenericError, UploadError};
use chrono::Utc;
use parking_lot::RwLock;
use proto::CHUNK_SIZE;
use proto::data::state::{Connection, State};
use proto::network::r#impl::request::UploadRequestPacket;
use proto::network::r#impl::response::UploadResponsePacket;
use rand::RngExt;
use rand::rngs::StdRng;
use std::sync::Arc;

impl PacketHandler for UploadRequestPacket {
    fn handle(
        connection: &mut Connection,
        data: Vec<u8>,
        state: &Arc<State<ServerConfig>>,
        server_database: &Arc<RwLock<UpserveDatabase>>,
    ) -> Result<(), GenericError> {
        let request: UploadRequestPacket = bitcode::decode(&data)?;
        let mut database = server_database.write();

        if database
            .content
            .values
            .iter()
            .any(|content| content.hash == request.hash)
        {
            return Err(GenericError::Upload(UploadError::Duplicate));
        }

        let computed_size: u64 = (request.chunks.len() as u64).saturating_mul(CHUNK_SIZE);
        if let Some(max_size_mb) = state.config.upload.max_mb {
            let max_size: u64 = max_size_mb.saturating_mul(1_000_000);

            if computed_size > max_size {
                return Err(UploadError::TooBig(max_size_mb).into());
            }
        }

        if request.size > computed_size {
            return Err(
                UploadError::TooBig(computed_size.max(1_000_000).wrapping_div(1_000_000)).into(),
            ); // TOOD: New error
        }

        let mut rand: StdRng = rand::make_rng();

        // TODO: Temporary; implement a good character set!
        let id = state.config.upload.id.generate_id();
        let key = rand.random();

        database.content.insert(Content {
            hash: request.hash,
            chunks: request.chunks,
            id: id.clone(),
            name: request.name,
            r#type: None,
            mime: None,
            upload_date: Utc::now().timestamp_millis(),
            size: request.size,
            key,
        });

        connection.send_packet(&state, UploadResponsePacket { key, id })?;

        Ok(())
    }
}
