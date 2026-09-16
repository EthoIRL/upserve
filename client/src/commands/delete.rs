use crate::commands::command::{Command, CommandError};
use crate::data::config::ClientConfig;
use clap_derive::Args;
use proto::data::state::{Connection, State};
use proto::network::r#impl::delete::DeletePacket;
use proto::network::r#impl::message::{MessagePacket, ResponseType};
use proto::network::packet::PacketInfo;
use std::sync::Arc;
use tracing::{error, info, warn};

#[derive(Debug, Args)]
pub struct DeleteCommand {
    /// Identifier/ID for file ["Pum3h9", "aW40G1"]
    pub target: String,
}

impl Command for DeleteCommand {
    fn handle(
        &self,
        connection: &mut Connection,
        state: &Arc<State<ClientConfig>>,
    ) -> Result<(), CommandError> {
        info!("Sending deletion request: {}", &self.target);

        if let Err(err) = connection.send_packet(state, DeletePacket::new(self.target.clone())) {
            error!(
                "Failed to send deletion request, catastrophic error! ({})",
                err
            );
        }

        state.generic_connection(connection, |_, id, data| {
            match id {
                MessagePacket::ID => {
                    let Ok(response) = bitcode::decode::<MessagePacket>(&data) else {
                        error!("Failed to decode response packet");
                        return false;
                    };

                    match response.r#type {
                        ResponseType::Ok => info!("File successfully deleted!"),
                        ResponseType::Error => {
                            warn!("Failed to delete file ({})", response.message)
                        }
                    }
                }
                _ => error!("Delete parser cannot handle unknown packet! (ID: {})", id),
            }
            false
        });

        Ok(())
    }
}
