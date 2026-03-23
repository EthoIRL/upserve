use std::fs::File;
use std::io;
use std::io::Read;
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;
use chrono::{Local, TimeZone, Utc};
use human_bytes::human_bytes;
use infer::MatcherType;
use thiserror::Error;
use tracing::{error, info, warn};
use xxhash_rust::xxh3::xxh3_64;
use proto::data::config::ClientConfig;
use proto::data::state::State;
use proto::ID_LENGTH;
use proto::packets::generic::{ContentMetadata, ContentType, DeletePacket, GenericPacket, GenericResponsePacket, ListPacket, ResponseType, UploadPacket};

#[derive(Error, Debug)]
pub enum UploadError {
    #[error("Path is a directory, not a file")]
    Directory,

    #[error("Filesystem error occurred")]
    File,

    #[error("Network error occurred while uploading ({0})")]
    NetworkError(#[from] io::Error),

    #[error("Could not infer file mimetype")]
    Mime
}

pub fn handle_upload(mut stream: TcpStream, state: &Arc<State<ClientConfig>>, file_path: &PathBuf, packet_sequence: &mut u64) -> Result<(), UploadError> {
    if file_path.is_dir() {
        return Err(UploadError::Directory);
    }

    let Some(file_name) = file_path.file_prefix() else {
        return Err(UploadError::File);
    };

    let file_name = file_name.to_string_lossy().to_string();

    let file_extension = match file_path.extension() {
        None => String::new(),
        Some(extension) => extension.to_string_lossy().to_string()
    };

    let mut file = File::open(file_path)
        .map_err(|err| UploadError::NetworkError(err))?;

    let mut data = Vec::new();
    file.read_to_end(&mut data)
        .map_err(|err| UploadError::NetworkError(err))?;

    let file_size = data.len();

    let file_hash = xxh3_64(&data);

    let file_mime = infer::get(&data)
        .ok_or(UploadError::Mime)?;

    // TODO: We can easily support generic text/markdown files being viewed

    let file_type = match file_mime.matcher_type() {
        MatcherType::Audio => ContentType::Audio,
        MatcherType::Image => ContentType::Image,
        MatcherType::Text => ContentType::Text,
        MatcherType::Video => ContentType::Video,
        _ => ContentType::Other
    };

    let data_chunks: Vec<Vec<u8>> = data.chunks(65536)
        .map(|chunk| chunk.to_vec())
        .collect();

    let total_chunks = data_chunks.len();

    let file_id = proto::generate_id(ID_LENGTH);
    info!("ID Generated: {}", &file_id);

    for (chunk_index, chunk_data) in data_chunks.into_iter().enumerate() {
        let chunk_hash = xxh3_64(&chunk_data);

        let chunk_upload_packet = UploadPacket {
            meta_data: ContentMetadata {
                id: file_id.clone(),
                name: file_name.clone(),
                ext: file_extension.clone(),
                size: file_size as u32,
                length: None,
                r#type: file_type.clone(),
                mime_type: file_mime.to_string(),
                upload_date: Utc::now().timestamp(),
            } ,
            file_hash,
            chunk: chunk_index as u32,
            total_chunks: total_chunks as u32,
            chunk_hash,
            chunk_data,
        };

        if let Err(err) = state.send_packet(&mut stream, UploadPacket::ID, bitcode::encode(&chunk_upload_packet), packet_sequence) {
            error!("Failed to send chunk, catastrophic error! ({})", err);
        }
    }

    info!("Sent all file chunks, waiting for response...");
    state.generic_connection(stream, |stream, id, data| {
        match id {
            GenericResponsePacket::ID => {
                let response: GenericResponsePacket = match bitcode::decode::<GenericResponsePacket>(&data) {
                    Ok(response) => response,
                    Err(err) => {
                        warn!("Failed to response packet ({})", err);
                        return false;
                    }
                };

                match response.r#type {
                    ResponseType::OK => {
                        info!("File successfully uploaded!");
                    }
                    ResponseType::ERROR => {
                        warn!("Failed to upload file ({})", response.message);

                    }
                }
            }
            _ => warn!("Upload parser cannot handle unknown packet! (ID: {})", id),
        }

        return false;
    });

    Ok(())
}

pub fn handle_delete(mut stream: TcpStream, state: &Arc<State<ClientConfig>>, id: &String, packet_sequence: &mut u64) -> io::Result<()> {
    let delete_request = DeletePacket {
        id: id.clone(),
    };

    info!("Sending deletion request: {}", id);
    if let Err(err) = state.send_packet(&mut stream, DeletePacket::ID, bitcode::encode(&delete_request), packet_sequence) {
        error!("Failed to send deletion request, catastrophic error! ({})", err);
    }

    state.generic_connection(stream, |stream, id, data| {
        match id {
            GenericResponsePacket::ID => {
                let response: GenericResponsePacket = match bitcode::decode::<GenericResponsePacket>(&data) {
                    Ok(response) => response,
                    Err(err) => {
                        warn!("Failed to response packet ({})", err);
                        return false;
                    }
                };

                match response.r#type {
                    ResponseType::OK => {
                        info!("File successfully deleted!");
                    }
                    ResponseType::ERROR => {
                        warn!("Failed to delete file ({})", response.message);

                    }
                }
            }
            _ => warn!("Upload parser cannot handle unknown packet! (ID: {})", id),
        }
        false
    });

    Ok(())
}

pub fn handle_list(mut stream: TcpStream, state: &Arc<State<ClientConfig>>, packet_sequence: &mut u64) -> io::Result<()> {
    if let Err(err) = state.send_packet(&mut stream, ListPacket::ID, vec![], packet_sequence) {
        error!("Failed to send chunk, catastrophic error! ({})", err);
    }

    state.generic_connection(stream, |stream, id, data| {
        match id {
            ListPacket::ID => {
                let list: ListPacket = match bitcode::decode::<ListPacket>(&data) {
                    Ok(list) => list,
                    Err(err) => {
                        warn!("Failed to response packet ({})", err);
                        return false;
                    }
                };

                if list.meta_data.is_empty() {
                    info!("Couldn't find any uploads!");
                    return false;
                }

                for meta_data in list.meta_data {
                    let upload_timestamp = Utc.timestamp_opt(meta_data.upload_date, 0)
                        .unwrap()
                        .with_timezone(&Local);

                    let upload_date = upload_timestamp
                        .format("%m-%d-%y %H:%M:%S")
                        .to_string();

                    println!("[{}] {}.{} - {} - {} - {}", meta_data.id, meta_data.name, meta_data.ext, human_bytes(meta_data.size), meta_data.mime_type, upload_date);
                }
            },
            GenericResponsePacket::ID => {
                let response: GenericResponsePacket = match bitcode::decode::<GenericResponsePacket>(&data) {
                    Ok(response) => response,
                    Err(err) => {
                        warn!("Failed to response packet ({})", err);
                        return false;
                    }
                };

                warn!("An error occurred while requesting all known uploads! ({:#?}, {})", response.r#type, response.message);
            },
            _ => warn!("Upload parser cannot handle unknown packet! (ID: {})", id),
        }

        return false;
    });

    Ok(())
}