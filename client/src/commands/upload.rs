use crate::commands::command::{Command, CommandError, UploadError};
use crate::data::config::ClientConfig;
use crate::utils::source::Source;
use crate::utils::zip::zip_directory;
use clap_derive::Args;
use comfy_table::modifiers::UTF8_ROUND_CORNERS;
use comfy_table::presets::UTF8_FULL_CONDENSED;
use comfy_table::{Attribute, Cell, Color, ContentArrangement, Table};
use human_bytes::human_bytes;
use indicatif::{ProgressBar, ProgressStyle};
use proto::CHUNK_SIZE;
use proto::data::state::{Connection, State};
use proto::network::r#impl::chunk::ChunkPacket;
use proto::network::r#impl::message::{MessagePacket, ResponseType};
use proto::network::r#impl::request::UploadRequestPacket;
use proto::network::r#impl::response::UploadResponsePacket;
use proto::network::packet::PacketInfo;
use std::fs::OpenOptions;
use std::hash::Hasher;
use std::io::{Cursor, Read, Seek};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use tracing::error;
use xxhash_rust::xxh3::{Xxh3, xxh3_64};

#[derive(Debug, Args)]
pub struct UploadCommand {
    /// Path to file ["D:/videos/01-12-44.mp4", "./image.jpg", or "D:/Programming/config.txt"]
    file_paths: Vec<PathBuf>,
}

impl Command for UploadCommand {
    fn handle(
        &self,
        connection: &mut Connection,
        state: &Arc<State<ClientConfig>>,
    ) -> Result<(), CommandError> {
        let mut table = Table::new();
        table
            .load_preset(UTF8_FULL_CONDENSED)
            .apply_modifier(UTF8_ROUND_CORNERS)
            .set_content_arrangement(ContentArrangement::Dynamic)
            .set_header(vec![
                Cell::new("Status").add_attribute(Attribute::Bold),
                Cell::new("ID").add_attribute(Attribute::Bold),
                Cell::new("Name").add_attribute(Attribute::Bold),
                Cell::new("Size").add_attribute(Attribute::Bold),
            ]);

        for file_path in &self.file_paths {
            let Some(file_name) = file_path.file_name() else {
                return Err(UploadError::Name(file_path.clone()).into());
            };

            let mut name = file_name.to_string_lossy().to_string();

            if file_path.is_dir() {
                name.push_str(".zip");
            }

            let (mut reader, size) = match file_path.is_file() {
                true => {
                    let file = OpenOptions::new().read(true).open(&file_path)?;

                    let size = file.metadata()?.len();

                    (Source::File(file), size)
                }
                false => {
                    let data: Vec<u8> = zip_directory(&file_path).map_err(UploadError::from)?;

                    let size = data.len() as u64;

                    (Source::Other(Cursor::new(data)), size)
                }
            };

            let mut buffer = vec![0u8; CHUNK_SIZE as usize];
            let mut hasher = Xxh3::new();

            let mut chunk_hashes: Vec<u64> = vec![];

            loop {
                let length = reader.read(&mut buffer)?;

                if length == 0 {
                    break;
                };

                chunk_hashes.push(xxh3_64(&buffer[..length]));
                hasher.write(&buffer[..length]);
            }

            let hash = hasher.digest128();
            drop(hasher);

            let upload_request = UploadRequestPacket {
                name: name.clone(),
                hash,
                chunks: chunk_hashes,
                size,
            };

            if let Err(err) = connection.send_packet(&state, upload_request) {
                error!(
                    "[{}] Failed to send request packet,  catastrophic error! ({})",
                    name, err
                );
                continue;
            }

            let mut upload_response: Option<UploadResponsePacket> = None;

            state.generic_connection(connection, |_, id, data| {
                match id {
                    MessagePacket::ID => {
                        let message = match bitcode::decode::<MessagePacket>(&data) {
                            Ok(response) => response,
                            Err(err) => {
                                error!("[{}] Failed to decode message packet ({})", name, err);
                                return false;
                            }
                        };

                        if message.r#type == ResponseType::Error {
                            error!("[{}] Failed to upload file ({})", name, message.message);
                        }
                    }
                    UploadResponsePacket::ID => {
                        upload_response = match bitcode::decode::<UploadResponsePacket>(&data) {
                            Ok(response) => Some(response),
                            Err(err) => {
                                error!("[{}] Failed to decode response packet ({})", name, err);
                                return false;
                            }
                        };
                    }
                    _ => error!("[{}] Unknown upload request response (ID: {}) ", name, id),
                }

                return false;
            });

            let Some(upload_response) = upload_response else {
                continue;
            };

            let progress_bar = ProgressBar::new(size);
            progress_bar
                .set_style(
                    ProgressStyle::with_template("[{msg}] [{elapsed_precise}] [{wide_bar:.cyan/blue}] {decimal_bytes}/{decimal_total_bytes} ({decimal_bytes_per_sec}, {eta})")
                        .unwrap_or(ProgressStyle::default_bar())
                        .progress_chars("#>-")
                );
            progress_bar.set_message(name.clone());

            let (tx, rx) = crossbeam_channel::bounded::<ChunkPacket>(state.config.upload.queue);
            let mut worker_handles = vec![];

            for _ in 0..state.config.upload.connections {
                let rx = rx.clone();
                let mut worker_conn = connection.create_sibling()?;
                let worker_state = state.create_sibling();
                let worker_name = name.clone();
                let worker_progress = progress_bar.clone(); 

                let handle = thread::spawn(move || {
                    while let Ok(packet) = rx.recv() {
                        if let Err(err) = worker_conn.send_packet(&worker_state, packet) {
                            error!("[{}] Failed to send chunk packet: {}", worker_name, err);
                            break;
                        }

                        worker_state.generic_connection(
                            &mut worker_conn,
                            |_, response_id, data| {
                                match response_id {
                                    MessagePacket::ID => {
                                        let message = match bitcode::decode::<MessagePacket>(&data)
                                        {
                                            Ok(response) => response,
                                            Err(err) => {
                                                error!(
                                                    "[{}] Failed to decode message packet ({})",
                                                    worker_name, err
                                                );
                                                return false;
                                            }
                                        };

                                        if let ResponseType::Error = message.r#type {
                                            error!(
                                                "[{}] Failed to upload chunk ({})",
                                                worker_name, message.message
                                            );
                                            
                                            return false;
                                        }
                                        
                                        worker_progress.inc(CHUNK_SIZE);
                                    }
                                    _ => error!(
                                        "[{}] Unknown final chunk response (ID: {})",
                                        worker_name, response_id
                                    ),
                                }
                                false
                            },
                        );
                    }
                });
                worker_handles.push(handle);
            }

            reader.rewind()?;
            let mut id: u32 = 0;

            loop {
                let length = reader.read(&mut buffer)?;

                if length == 0 {
                    break;
                };

                let packet = ChunkPacket {
                    key: upload_response.key,
                    id,
                    data: buffer[..length].to_vec(),
                };

                if tx.send(packet).is_err() {
                    error!("[{}] Worker pool crashed or dropped channel", name);
                    break;
                }

                id += 1;
            }

            drop(tx);

            for handle in worker_handles {
                let _ = handle.join();
            }

            progress_bar.finish();

            let terminal_packet = ChunkPacket {
                key: upload_response.key.clone(),
                id: u32::MAX,
                data: vec![],
            };

            if let Err(err) = connection.send_packet(&state, terminal_packet) {
                error!("[{}] Failed to send terminal packet: {}", name, err);
            }

            let mut success = false;
            progress_bar.finish();

            state.generic_connection(connection, |_, response_id, data| {
                match response_id {
                    MessagePacket::ID => {
                        let message = match bitcode::decode::<MessagePacket>(&data) {
                            Ok(response) => response,
                            Err(err) => {
                                error!("[{}] Failed to decode message packet ({})", name, err);
                                return false;
                            }
                        };

                        match message.r#type {
                            ResponseType::Error => {
                                error!("[{}] Failed to upload file ({})", name, message.message);
                            }
                            ResponseType::Ok => success = true,
                        }
                    }
                    _ => error!(
                        "[{}] Unknown final chunk response (ID: {})",
                        name, response_id
                    ),
                }
                false
            });

            let status = match success {
                true => Cell::new("Uploaded").fg(Color::Green),
                false => Cell::new("Failed").fg(Color::Red),
            };

            table.add_row(vec![
                status,
                Cell::new(&upload_response.id).fg(Color::Cyan),
                Cell::new(name.clone()),
                Cell::new(human_bytes(size as f64)).fg(Color::Green),
            ]);
        }

        if !table.is_empty() {
            println!("\n\n{table}\n\n");
        }

        Ok(())
    }
}
