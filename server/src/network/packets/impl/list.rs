use std::sync::Arc;
use parking_lot::RwLock;
use proto::data::config::ServerConfig;
use proto::data::content::ContentMetadata;
use proto::data::state::{Connection, State};
use proto::network::r#impl::list::ListPacket;
use crate::data::database::UpserveDatabase;
use crate::network::packets::client::PacketHandler;
use crate::network::packets::error::GenericError;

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