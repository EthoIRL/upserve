use crate::data::config::ServerConfig;
use crate::data::database::UpserveDatabase;
use crate::network::packets::client::PacketHandler;
use crate::network::packets::error::GenericError;
use parking_lot::RwLock;
use proto::data::state::{Connection, State};
use proto::network::r#impl::list::{ListPacket, Metadata};
use std::sync::Arc;

impl PacketHandler for ListPacket {
    fn handle(
        connection: &mut Connection,
        _: Vec<u8>,
        state: &Arc<State<ServerConfig>>,
        server_database: &Arc<RwLock<UpserveDatabase>>,
    ) -> Result<(), GenericError> {
        let content = server_database
            .read()
            .content
            .values
            .iter()
            .map(|content| Metadata {
                id: content.id.clone(),
                name: content.name.clone(),
                mime: content.mime.clone().unwrap_or(String::from("unknown")),
                upload_date: content.upload_date,
                size: content.size,
            })
            .collect();

        connection.send_packet(state, ListPacket::new(content))?;

        Ok(())
    }
}
