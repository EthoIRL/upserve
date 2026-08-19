use std::sync::Arc;
use parking_lot::RwLock;
use proto::data::config::ServerConfig;
use proto::data::state::{Connection, State};
use proto::network::r#impl::delete::DeletePacket;
use proto::network::r#impl::response::GenericResponsePacket;
use crate::data::database::UpserveDatabase;
use crate::network::packets::client::PacketHandler;
use crate::network::packets::error::{DeleteError, GenericError};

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