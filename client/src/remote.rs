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
use xxhash_rust::xxh3::xxh3_64;
use proto::data::config::ClientConfig;
use proto::data::content::{ContentMetadata, ContentType};
use proto::data::state::{Connection, State};
use proto::network::packet::PacketInfo;
use proto::network::r#impl::delete::DeletePacket;
use proto::network::r#impl::list::ListPacket;
use proto::network::r#impl::response::{GenericResponsePacket, ResponseType};
use proto::network::r#impl::upload::UploadPacket;

#[derive(Error, Debug)]
pub enum UploadError {
    #[error("Failed to read and parse directory ({0})")]
    Directory(PathBuf),
    
    #[error("Failed to read file from disk ({0}, {1})")]
    Read(PathBuf, io::Error),

    #[error("File has no name? ({0})")]
    Name(PathBuf)
}

struct FileInfo {
    name: String,
    extension: String,
    size: usize,
    hash: u64,
    mime: Option<Type>,
    r#type: ContentType,
    chunks: Vec<Vec<u8>>,
    id: String
}

pub fn handle_upload(connection: &mut Connection, state: &Arc<State<ClientConfig>>, file_paths: &Vec<PathBuf>) -> Result<(), UploadError> {
    let mut table = Table::new();
    table
        .load_preset(UTF8_FULL_CONDENSED)
        .apply_modifier(UTF8_ROUND_CORNERS)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_header(vec![
            Cell::new("ID").fg(Color::Cyan).add_attribute(Attribute::Bold),
            Cell::new("Name").add_attribute(Attribute::Bold),
            Cell::new("Size").add_attribute(Attribute::Bold),
            Cell::new("Type").add_attribute(Attribute::Bold)
        ]);

    let mut file_info: Vec<FileInfo> = Vec::new();
    
    for file_path  in file_paths {
        file_info.append(&mut traverse_directory(file_path, &mut table, state)?);
    }

    println!("\n{table}\n");

    for file in file_info {
        let progress_bar = ProgressBar::new(file.size as u64);
        progress_bar
            .set_style(
                ProgressStyle::with_template("[{elapsed_precise}] [{wide_bar:.cyan/blue}] {decimal_bytes}/{decimal_total_bytes} ({decimal_bytes_per_sec}, {eta})")
                    .unwrap_or(ProgressStyle::default_bar())
                    .progress_chars("#>-")
            );
        
        let mut upload_failed = false;
        let total_chunks = file.chunks.len() as u32;
        
        for (chunk_index, chunk_data) in file.chunks.into_iter().enumerate() {
            let chunk_hash = xxh3_64(&chunk_data);

            let chunk_upload_packet = UploadPacket {
                meta_data: ContentMetadata {
                    id: file.id.clone(),
                    name: file.name.clone(),
                    ext: file.extension.clone(),
                    size: file.size as u32,
                    length: None,
                    r#type: file.r#type.clone(),
                    mime_type: file.mime.map(|mime| mime.to_string())
                        .unwrap_or("application/octet-stream".to_string()),
                    upload_date: Utc::now().timestamp(),
                } ,
                file_hash: file.hash,
                chunk: chunk_index as u32,
                total_chunks,
                chunk_hash,
                chunk_data,
            };

            if let Err(err) = connection.send_packet(&state, chunk_upload_packet) {
                error!("Failed to send chunk, catastrophic error! ({})", err);
                progress_bar.abandon();
                break;
            }

            state.generic_connection(connection, |_, id, data| {
                match id {
                    GenericResponsePacket::ID => {
                        let Ok(response) = bitcode::decode::<GenericResponsePacket>(&data) else {
                            error!("Failed to decode response packet");
                            return false;
                        };

                        if response.r#type == ResponseType::Error {
                            error!("Failed to upload file ({})", response.message);
                            upload_failed = true;
                        }
                    }
                    _ => error!("Upload parser cannot handle unknown packet! (ID: {})", id)
                }
                
                return false;
            });
            
            if upload_failed {
                progress_bar.abandon();
                break;
            }
            
            progress_bar.set_position(chunk_index as u64 * proto::CHUNK_SIZE as u64);
        }
        
        if !upload_failed {
            progress_bar.finish();
        }
    }
    Ok(())
}

fn traverse_directory(path: &PathBuf, table: &mut Table, state: &Arc<State<ClientConfig>>) -> Result<Vec<FileInfo>, UploadError> {
    let mut file_info = Vec::new();

    if path.is_dir() {
        let read_dir = path.read_dir()
            .map_err(|_| UploadError::Directory(path.clone()))?;

        for entry in read_dir {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue
            };

            let entry_path = entry.path();

            if entry_path.is_dir() {
                file_info.extend(traverse_directory(&entry_path, table, state)?);
                continue;
            }
            
            file_info.push(parse_file_request(&entry_path, table, state)?);
        }
    } else {
        file_info.push(parse_file_request(&path, table, state)?);
    }

    Ok(file_info)
}

fn parse_file_request(file_path: &PathBuf, table: &mut Table, state: &Arc<State<ClientConfig>>) -> Result<FileInfo, UploadError> {
    let Some(file_name) = file_path.file_prefix() else {
        return Err(UploadError::Name(file_path.clone()));
    };

    let name = file_name.to_string_lossy().to_string();

    let extension = file_path.extension()
        .and_then(OsStr::to_str)
        .map(|ext| ext.to_string())
        .unwrap_or(String::new());

    let data = fs::read(file_path)
        .map_err(|err| UploadError::Read(file_path.clone(), err))?;
    let size = data.len();
    let hash = xxh3_64(&data);
    let mime = infer::get(&data);

    let r#type = match mime {
        None => ContentType::Other,
        Some(r#type) => match r#type.matcher_type() {
            MatcherType::Audio => ContentType::Audio,
            MatcherType::Image => ContentType::Image,
            MatcherType::Text => ContentType::Text,
            MatcherType::Video => ContentType::Video,
            _ => ContentType::Other
        }
    };

    let chunks: Vec<Vec<u8>> = data
        .chunks(proto::CHUNK_SIZE)
        .map(|chunk| chunk.to_vec())
        .collect();

    let id = proto::generate_id(&state.config.ids.1, state.config.ids.0);

    table.add_row(vec![
        Cell::new(&id).fg(Color::Cyan),
        Cell::new(format!("{}.{}", name, extension)),
        Cell::new(human_bytes(size as f64)).fg(Color::Green),
        Cell::new(mime.map(|mime| mime.to_string())
            .unwrap_or("application/octet-stream".to_string()))
    ]);

    Ok(FileInfo {
        name,
        extension,
        size,
        hash,
        mime,
        r#type,
        chunks,
        id,
    })
}

pub fn handle_delete(connection: &mut Connection, state: &Arc<State<ClientConfig>>, id: &String) -> io::Result<()> {
    info!("Sending deletion request: {}", id);

    if let Err(err) = connection.send_packet(state, DeletePacket::new(id.clone())) {
        error!("Failed to send deletion request, catastrophic error! ({})", err);
    }

    state.generic_connection(connection, |_, id, data| {
        match id {
            GenericResponsePacket::ID => {
                let Ok(response) = bitcode::decode::<GenericResponsePacket>(&data) else {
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

pub fn handle_list(connection: &mut Connection, state: &Arc<State<ClientConfig>>) -> io::Result<()> {
    if let Err(err) = connection.send_raw_packet(state, ListPacket::ID, vec![]) {
        error!("Failed to send chunk, catastrophic error! ({})", err);
    }

    state.generic_connection(connection, |_, id, data| {
        match id {
            ListPacket::ID => {
                let Ok(list_packet) = bitcode::decode::<ListPacket>(&data) else {
                    error!("Failed to decode response packet");
                    return false;
                };

                if list_packet.meta_data.is_empty() {
                    info!("Couldn't find any uploads!");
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
                    error!("Failed to decode response packet");
                    return false;
                };

                error!("An error occurred while requesting all known uploads! ({:#?}, {})", response.r#type, response.message);
            },
            _ => error!("List parser cannot handle unknown packet! (ID: {})", id)
        }

        return false;
    });

    Ok(())
}