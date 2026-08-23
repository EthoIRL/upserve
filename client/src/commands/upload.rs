use std::fs::OpenOptions;
use std::hash::Hasher;
use std::io::{Read, Seek};
use std::path::PathBuf;
use std::sync::Arc;
use clap_derive::Args;
use comfy_table::{Attribute, Cell, Color, ContentArrangement, Table};
use comfy_table::modifiers::UTF8_ROUND_CORNERS;
use comfy_table::presets::UTF8_FULL_CONDENSED;
use human_bytes::human_bytes;
use indicatif::{ProgressBar, ProgressStyle};
use tracing::error;
use xxhash_rust::xxh3::{xxh3_64, Xxh3};
use proto::CHUNK_SIZE;
use proto::data::state::{Connection, State};
use proto::network::packet::PacketInfo;
use proto::network::r#impl::chunk::ChunkPacket;
use proto::network::r#impl::message::{MessagePacket, ResponseType};
use proto::network::r#impl::request::UploadRequestPacket;
use proto::network::r#impl::response::UploadResponsePacket;
use crate::commands::command::{Command, CommandError, UploadError};
use crate::data::config::ClientConfig;

#[derive(Debug, Args)]
pub struct UploadCommand {
    /// Path to file ["D:/videos/01-12-44.mp4", "./image.jpg", or "D:/Programming/config.txt"]
    file_paths: Vec<PathBuf>
}

impl Command for UploadCommand {
    fn handle(&self, connection: &mut Connection, state: &Arc<State<ClientConfig>>) -> Result<(), CommandError> {
        let (files, directories): (Vec<PathBuf>, Vec<PathBuf>) = self.file_paths
            .clone()
            .into_iter()
            .partition(|path| path.is_file());

        let mut table = Table::new();
        table
            .load_preset(UTF8_FULL_CONDENSED)
            .apply_modifier(UTF8_ROUND_CORNERS)
            .set_content_arrangement(ContentArrangement::Dynamic)
            .set_header(vec![
                Cell::new("ID").fg(Color::Cyan).add_attribute(Attribute::Bold),
                Cell::new("Name").add_attribute(Attribute::Bold),
                Cell::new("Size").add_attribute(Attribute::Bold)
            ]);

        for file_path in files {
            let mut file = OpenOptions::new()
                .read(true)
                .open(&file_path)?;
            
            let mut buffer = vec![0u8; CHUNK_SIZE as usize];
            let mut hasher = Xxh3::new();
            
            let mut chunk_hashes: Vec<u64> = vec![];
            
            loop {
                let length = file.read(&mut buffer)?;
                
                if length == 0 {
                    break;
                };

                chunk_hashes.push(xxh3_64(&buffer));
                hasher.write(&buffer);
            }
            
            let hash = hasher.digest128();
            let Some(file_name) = file_path.file_name() else {
                return Err(UploadError::Name(file_path).into());
            };
            
            let name = file_name
                .to_string_lossy()
                .to_string();
            
            let size = file
                .metadata()?
                .len();
            
            let upload_request = UploadRequestPacket {
                name: name.clone(),
                hash,
                chunks: chunk_hashes,
                size,
            };

            if let Err(err) = connection.send_packet(&state, upload_request) {
                error!("Failed to send request upload packet, catastrophic error! ({})", err);
                continue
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
                continue 
            };

            let progress_bar = ProgressBar::new(size);
            progress_bar
                .set_style(
                    ProgressStyle::with_template("[{msg}] [{elapsed_precise}] [{wide_bar:.cyan/blue}] {decimal_bytes}/{decimal_total_bytes} ({decimal_bytes_per_sec}, {eta})")
                        .unwrap_or(ProgressStyle::default_bar())
                        .progress_chars("#>-")
                );
            progress_bar.set_message(name.clone());
            
            table.add_row(vec![
                Cell::new(&upload_response.id).fg(Color::Cyan),
                Cell::new(name),
                Cell::new(human_bytes(size as f64)).fg(Color::Green)
            ]);

            file.rewind()?;
            let mut id: u32 = 0;
            
            loop {
                let length = file.read(&mut buffer)?;

                if length == 0 {
                    let chunk_packet = ChunkPacket {
                        key: upload_response.key,
                        id: u32::MAX,
                        data: vec![],
                    };

                    if let Err(err) = connection.send_packet(&state, chunk_packet) {
                        error!("Failed to send chunk packet, catastrophic error! ({})", err);
                    }

                    state.generic_connection(connection, |_, id, data| {
                        match id {
                            MessagePacket::ID => {
                                progress_bar.abandon();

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
                    
                    break;
                };

                let chunk_packet = ChunkPacket {
                    key: upload_response.key,
                    id,
                    data: buffer.to_vec(),
                };

                if let Err(err) = connection.send_packet(&state, chunk_packet) {
                    error!("Failed to send chunk packet, catastrophic error! ({})", err);
                    progress_bar.abandon();
                    break
                }

                progress_bar.set_position(id as u64 * CHUNK_SIZE);
                
                id += 1;
            }

            progress_bar.finish();
        }

        println!("\n{table}\n");

        Ok(())
    }
}