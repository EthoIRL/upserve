use std::net::SocketAddr;
use std::sync::Arc;
use parking_lot::RwLock;
use tracing::{info, warn};
use proto::data::state::{Connection, State};
use proto::network::packet::PacketInfo;
use proto::network::r#impl::chunk::ChunkPacket;
use proto::network::r#impl::delete::DeletePacket;
use proto::network::r#impl::message::MessagePacket;
use proto::network::r#impl::request::UploadRequestPacket;
use proto::network::r#impl::response::UploadResponsePacket;
use crate::data::config::ServerConfig;
use crate::data::database::UpserveDatabase;
use crate::network::packets::error::GenericError;

pub trait PacketHandler {
    fn handle(connection: &mut Connection, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>) -> Result<(), GenericError>;
}

pub fn handle_client_packet(connection: &mut Connection, peer_address: SocketAddr, id: u8, data: Vec<u8>, state: &Arc<State<ServerConfig>>, server_database: &Arc<RwLock<UpserveDatabase>>) {
    info!("[{}:{}] Client requested packet [{}]", peer_address.ip(), peer_address.port(), id);

    let response = match id {
        // ListPacket::ID => ListPacket::handle(connection, data, state, server_database),
        UploadRequestPacket::ID => UploadRequestPacket::handle(connection, data, state, server_database),
        ChunkPacket::ID => ChunkPacket::handle(connection, data, state, server_database),
        DeletePacket::ID => DeletePacket::handle(connection, data, state, server_database),
        _ => Err(GenericError::Unknown(id))
    };

    if let Err(err) = response {
        warn!("[{}:{}] {}", peer_address.ip(), peer_address.port(), err);

        if let Err(err) = connection.send_packet(state, MessagePacket::error(err.to_string())) {
            warn!("Failed to send generic response packet! ({})", err);
        };
    }
}