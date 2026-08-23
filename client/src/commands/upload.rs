use std::{fs, io};
use std::path::PathBuf;
use std::sync::Arc;
use clap_derive::Args;
use thiserror::Error;
use tracing::{error, info};
use xxhash_rust::xxh3::{xxh3_128, xxh3_64};
use proto::data::state::{Connection, State};
use proto::network::packet::PacketInfo;
use proto::network::r#impl::chunk::ChunkPacket;
use proto::network::r#impl::message::{MessagePacket, ResponseType};
use proto::network::r#impl::request::UploadRequestPacket;
use proto::network::r#impl::response::UploadResponsePacket;
use crate::commands::command::{Command, CommandError};
use crate::data::config::ClientConfig;

#[derive(Debug, Args)]
pub struct UploadCommand {
    /// Path to file ["D:/videos/01-12-44.mp4", "./image.jpg", or "D:/Programming/config.txt"]
    file_paths: Vec<PathBuf>
}

#[derive(Error, Debug)]
pub enum UploadError {
    #[error("Failed to read and parse directory ({0})")]
    Directory(PathBuf),

    #[error("Failed to read file from disk ({0}, {1})")]
    Read(PathBuf, io::Error),

    #[error("File has no name? ({0})")]
    Name(PathBuf)
}

impl Command for UploadCommand {
    fn handle(&self, connection: &mut Connection, state: &Arc<State<ClientConfig>>) -> Result<(), CommandError> {
        let file_path = &self.file_paths[0];

        let data = fs::read(file_path)
            .map_err(|err| UploadError::Read(file_path.clone(), err))
            .unwrap();

        let Some(file_name) = file_path.file_name() else {
            panic!("todo");
            // return Err(UploadError::Name(file_path.clone()));
        };

        let name = file_name
            .to_string_lossy()
            .to_string();

        let size = data.len();
        let hash = xxh3_128(&data);

        let chunks: Vec<Vec<u8>> = data
            .chunks(proto::CHUNK_SIZE as usize)
            .map(|chunk| chunk.to_vec())
            .collect();

        let chunk_hashes: Vec<u64> = chunks
            .iter()
            .map(|chunk | xxh3_64(&chunk))
            .collect();

        let upload_request_packet = UploadRequestPacket {
            name,
            hash,
            chunks: chunk_hashes,
            size: size as u64,
        };

        if let Err(err) = connection.send_packet(&state, upload_request_packet) {
            error!("Failed to send request upload packet, catastrophic error! ({})", err);
            panic!("gg");
        }

        let mut upload_response: Option<UploadResponsePacket> = None;

        state.generic_connection(connection, |_, id, data| {
            match id {
                MessagePacket::ID => {
                    let Ok(response) = bitcode::decode::<MessagePacket>(&data) else {
                        error!("Failed to decode message packet");
                        return false;
                    };

                    if response.r#type == ResponseType::Error {
                        error!("Failed to upload file ({})", response.message);
                    }
                },
                UploadResponsePacket::ID => {
                    let Ok(response) = bitcode::decode::<UploadResponsePacket>(&data) else {
                        error!("Failed to decode upload response packet");
                        return false;
                    };

                    upload_response = Some(response);
                }
                _ => error!("Upload parser cannot handle unknown packet! (ID: {})", id)
            }

            return false;
        });

        let Some(upload_response) = upload_response else {
            panic!("bad resopnsee");
        };

        info!("{}", upload_response.id);

        for (id, chunk) in chunks.iter().enumerate() {
            let chunk_packet = ChunkPacket {
                key: upload_response.key,
                id: id as u32,
                data: chunk.clone(),
            };

            if let Err(err) = connection.send_packet(&state, chunk_packet) {
                error!("Failed to send chunk packet, catastrophic error! ({})", err);
                panic!("gg");
            }

            state.generic_connection(connection, |_, id, data| {
                match id {
                    MessagePacket::ID => {
                        let Ok(response) = bitcode::decode::<MessagePacket>(&data) else {
                            error!("Failed to decode message packet");
                            return false;
                        };

                        if response.r#type == ResponseType::Error {
                            error!("Failed to upload file ({})", response.message);
                        }
                    },
                    _ => error!("Upload parser cannot handle unknown packet! (ID: {})", id)
                }

                return false;
            });
        }

        let chunk_packet = ChunkPacket {
            key: upload_response.key,
            id: u32::MAX,
            data: vec![],
        };

        if let Err(err) = connection.send_packet(&state, chunk_packet) {
            error!("Failed to send chunk packet, catastrophic error! ({})", err);
            panic!("gg");
        }

        Ok(())
    }
}