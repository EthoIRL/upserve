use std::fs::File;
use std::io;
use std::io::Read;
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;
use chrono::{Local, TimeZone, Utc};
use comfy_table::{Attribute, Cell, Color, ContentArrangement, Table};
use comfy_table::modifiers::UTF8_ROUND_CORNERS;
use comfy_table::presets::{UTF8_FULL, UTF8_FULL_CONDENSED};
use human_bytes::human_bytes;
use indicatif::{ProgressBar, ProgressStyle};
use infer::{MatcherType, Type};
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

    let file_mime = infer::get(&data);

    // TODO: We can easily support generic text/markdown files being viewed

    let file_type = match file_mime {
        None => ContentType::Other,
        Some(r#type) => match r#type.matcher_type() {
            MatcherType::Audio => ContentType::Audio,
            MatcherType::Image => ContentType::Image,
            MatcherType::Text => ContentType::Text,
            MatcherType::Video => ContentType::Video,
            _ => ContentType::Other
        }
    };

    let data_chunks: Vec<Vec<u8>> = data.chunks(65536)
        .map(|chunk| chunk.to_vec())
        .collect();

    let total_chunks = data_chunks.len();

    let file_id = proto::generate_id(ID_LENGTH);
    info!("[*] [UpServe] ID Generated: {}", &file_id);

    let progress_bar = ProgressBar::new(file_size as u64);
    progress_bar
        .set_style(
            ProgressStyle::with_template("{spinner:.green} [{elapsed_precise}] [{wide_bar:.cyan/blue}] {decimal_bytes}/{decimal_total_bytes} ({decimal_bytes_per_sec}, {eta})")
                .unwrap_or(ProgressStyle::default_bar())
                .progress_chars("#>-")
        );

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
                mime_type: file_mime.map(|mime| mime.to_string())
                    .unwrap_or("application/octet-stream".to_string()),
                upload_date: Utc::now().timestamp(),
            } ,
            file_hash,
            chunk: chunk_index as u32,
            total_chunks: total_chunks as u32,
            chunk_hash,
            chunk_data,
        };

        if let Err(err) = state.send_packet(chunk_upload_packet, &mut stream, packet_sequence) {
            error!("Failed to send chunk, catastrophic error! ({})", err);
        }

        progress_bar.set_position(chunk_index as u64 * 65536u64);
    }
    progress_bar.finish();

    info!("[*] [UpServe] Sent all file chunks, waiting for response...");
    state.generic_connection(stream, |_, id, data| {
        match id {
            GenericResponsePacket::ID => {
                let Ok(response) = bitcode::decode::<GenericResponsePacket>(&data) else {
                    error!("[*] [UpServe] Failed to decode response packet");
                    return false;
                };

                match response.r#type {
                    ResponseType::OK => info!("[*] [UpServe] File successfully uploaded!"),
                    ResponseType::ERROR => error!("[*] [UpServe] Failed to upload file ({})", response.message)
                }
            }
            _ => error!("[*] [UpServe] Upload parser cannot handle unknown packet! (ID: {})", id)
        }

        return false;
    });

    Ok(())
}

pub fn handle_delete(mut stream: TcpStream, state: &Arc<State<ClientConfig>>, id: &String, packet_sequence: &mut u64) -> io::Result<()> {
    info!("[*] [UpServe] Sending deletion request: {}", id);

    if let Err(err) = state.send_packet(DeletePacket::new(id.clone()), &mut stream, packet_sequence) {
        error!("[*] [UpServe] Failed to send deletion request, catastrophic error! ({})", err);
    }

    state.generic_connection(stream, |_, id, data| {
        match id {
            GenericResponsePacket::ID => {
                let Ok(response) = bitcode::decode::<GenericResponsePacket>(&data) else {
                    error!("[*] [UpServe] Failed to decode response packet");
                    return false;
                };

                match response.r#type {
                    ResponseType::OK => info!("[*] [UpServe] File successfully deleted!"),
                    ResponseType::ERROR => warn!("[*] [UpServe] Failed to delete file ({})", response.message)
                }
            }
            _ => error!("[*] [UpServe] Delete parser cannot handle unknown packet! (ID: {})", id)
        }
        false
    });

    Ok(())
}

pub fn handle_list(mut stream: TcpStream, state: &Arc<State<ClientConfig>>, packet_sequence: &mut u64) -> io::Result<()> {
    if let Err(err) = state.send_raw_packet(&mut stream, ListPacket::ID, vec![], packet_sequence) {
        error!("[*] [UpServe] Failed to send chunk, catastrophic error! ({})", err);
    }

    state.generic_connection(stream, |_, id, data| {
        match id {
            ListPacket::ID => {
                let Ok(list_packet) = bitcode::decode::<ListPacket>(&data) else {
                    error!("[*] [UpServe] Failed to decode response packet");
                    return false;
                };

                if list_packet.meta_data.is_empty() {
                    info!("[*] [UpServe] Couldn't find any uploads!");
                    return false;
                }

                let mut table = Table::new();
                table
                    .load_preset(UTF8_FULL_CONDENSED)
                    .apply_modifier(UTF8_ROUND_CORNERS)
                    .set_content_arrangement(ContentArrangement::Dynamic)
                    .set_header(vec![
                        Cell::new("ID").fg(Color::Cyan).add_attribute(Attribute::Bold),
                        Cell::new("Name").add_attribute(Attribute::Bold),
                        Cell::new("Size").add_attribute(Attribute::Bold),
                        Cell::new("Type").add_attribute(Attribute::Bold),
                        Cell::new("Modified (local)").add_attribute(Attribute::Bold),
                    ]);

                let total_size = list_packet.meta_data.iter().map(|m| m.size as f64).sum::<f64>();

                for meta in &list_packet.meta_data {
                    let ts = Utc.timestamp_opt(meta.upload_date, 0).unwrap().with_timezone(&Local);
                    table.add_row(vec![
                        Cell::new(&meta.id).fg(Color::Cyan),
                        Cell::new(format!("{}.{}", meta.name, meta.ext)),
                        Cell::new(human_bytes(meta.size)).fg(Color::Green),
                        Cell::new(&meta.mime_type),
                        Cell::new(ts.format("%F %R").to_string()),
                    ]);
                }

                table.add_row(vec![
                    Cell::new(format!("{} file(s)", list_packet.meta_data.len())).fg(Color::Yellow).add_attribute(Attribute::Bold),
                    Cell::new(""),
                    Cell::new(human_bytes(total_size)).add_attribute(Attribute::Bold),
                    Cell::new(""),
                    Cell::new(""),
                ]);

                println!("{table}");
            },
            GenericResponsePacket::ID => {
                let Ok(response) = bitcode::decode::<GenericResponsePacket>(&data) else {
                    error!("[*] [UpServe] Failed to decode response packet");
                    return false;
                };

                error!("[*] [UpServe] An error occurred while requesting all known uploads! ({:#?}, {})", response.r#type, response.message);
            },
            _ => error!("[*] [UpServe] List parser cannot handle unknown packet! (ID: {})", id)
        }

        return false;
    });

    Ok(())
}