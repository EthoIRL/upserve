use std::{fs, io};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Arc;
use chrono::{Local, TimeZone, Utc};
use comfy_table::{Attribute, Cell, Color, ContentArrangement, Table};
use comfy_table::modifiers::UTF8_ROUND_CORNERS;
use comfy_table::presets::UTF8_FULL_CONDENSED;
use human_bytes::human_bytes;
use indicatif::{ProgressBar, ProgressStyle};
use infer::{MatcherType, Type};
use thiserror::Error;
use tracing::{error, info, warn};
use xxhash_rust::xxh3::{xxh3_128, xxh3_64};
use proto::data::config::ClientConfig;
use proto::data::state::{Connection, State};
use proto::network::packet::PacketInfo;
use proto::network::r#impl::chunk::ChunkPacket;
use proto::network::r#impl::delete::DeletePacket;
use proto::network::r#impl::message::{MessagePacket, ResponseType};
use proto::network::r#impl::request::UploadRequestPacket;
use proto::network::r#impl::response::UploadResponsePacket;

#[derive(Error, Debug)]
pub enum UploadError {
    #[error("Failed to read and parse directory ({0})")]
    Directory(PathBuf),
    
    #[error("Failed to read file from disk ({0}, {1})")]
    Read(PathBuf, io::Error),

    #[error("File has no name? ({0})")]
    Name(PathBuf)
}

pub fn handle_upload(connection: &mut Connection, state: &Arc<State<ClientConfig>>, file_paths: &Vec<PathBuf>) -> Result<(), UploadError> {
    let file_path = &file_paths[0];

    let data = fs::read(file_path)
        .map_err(|err| UploadError::Read(file_path.clone(), err))?;

    let Some(file_name) = file_path.file_name() else {
        return Err(UploadError::Name(file_path.clone()));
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
            timed_key: upload_response.timed_key,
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
        timed_key: upload_response.timed_key,
        id: u32::MAX,
        data: vec![],
    };

    if let Err(err) = connection.send_packet(&state, chunk_packet) {
        error!("Failed to send chunk packet, catastrophic error! ({})", err);
        panic!("gg");
    }
    
    Ok(())
}

pub fn handle_delete(connection: &mut Connection, state: &Arc<State<ClientConfig>>, id: &String) -> io::Result<()> {
    info!("Sending deletion request: {}", id);

    if let Err(err) = connection.send_packet(state, DeletePacket::new(id.clone())) {
        error!("Failed to send deletion request, catastrophic error! ({})", err);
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
                    ResponseType::Error => warn!("Failed to delete file ({})", response.message)
                }
            }
            _ => error!("Delete parser cannot handle unknown packet! (ID: {})", id)
        }
        false
    });

    Ok(())
}