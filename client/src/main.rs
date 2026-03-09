use std::{env, fs, thread};
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;
use tracing::{error, info, warn};
use tracing_subscriber::FmtSubscriber;
use xxhash_rust::xxh3::{xxh3_64, Xxh3Builder, Xxh3Default};
use proto::data::config;
use proto::data::config::ClientConfig;
use proto::data::state::State;
use proto::packets::generic::{ContentMetadata, ContentType, GenericPacket, ListPacket, UploadPacket};
use crate::network::client;

mod network;

fn main() {
    tracing::subscriber::set_global_default(FmtSubscriber::new())
        .expect("Failed to set default tracing subscriber.");

    let home = match env::home_dir() {
        Some(home) => home,
        None => {
            error!("Couldn't find home directory, see https://doc.rust-lang.org/std/env/fn.home_dir.html");
            return;
        }
    };

    if !home.join(".upserve").exists() {
        if fs::create_dir(home.join(".upserve")).is_err() {
            error!("Failed to create .upserve directory in your home folder...");
            return;
        }
    }

    let config: ClientConfig = match config::load_config(home.join(".upserve").join("config.toml")) {
        Ok(config) => config,
        Err(err) => {
            error!("Failed to load config: {:#?}", err);
            return;
        }
    };

    let secret = config.shared_secret.clone();
    let client_state = Arc::new(State::new(config, secret));

    proto::setup_exit_handler(client_state.clone());

    let mut stream = match client::connect(client_state.config.master_ip, client_state.config.master_port, client_state.clone()) {
        Ok(stream) => stream,
        Err(err) => {
            error!("Error connecting to master server: {}", err);
            return;
        }
    };

    thread::sleep(Duration::from_secs(1));

    info!("sending test upload packet!");
    
    let mut test_file = File::open(PathBuf::from_str(r#"C:\Users\Etho\Downloads\PXL_20260127_072612077.jpg"#).unwrap()).unwrap();

    let mut data = Vec::new();
    test_file.read_to_end(&mut data).unwrap();

    let file_hash_test = xxh3_64(&data);

    let mime_type = infer::get(&data).expect("Could not determine mine type of file!");

    let chunks: Vec<Vec<u8>> = data.chunks(65536)
        .map(|chunk| chunk.to_vec())
        .collect();

    let id = proto::generate_id(6);
    info!("ID Generated: {}", id);

    let total_chunks = chunks.len();
    for (i, chunk) in chunks.into_iter().enumerate() {
        let chunk_hash = xxh3_64(&chunk);
        
        let upload_packet = UploadPacket {
            meta_data: ContentMetadata {
                id: id.clone(),
                name: "PXL_20260127_072612077_IMAGE_TEST".to_string(),
                ext: "png".to_string(),
                size: 2039,
                length: None,
                r#type: ContentType::Video,
                mime_type: mime_type.to_string(),
                upload_date: 0000,
            },
            file_hash: file_hash_test,
            chunk: i as u32,
            total_chunks: total_chunks as u32,
            chunk_hash,
            chunk_data: chunk,
        };
        
        let upload_packet_encode =  bitcode::encode(&upload_packet);
        
        if let Err(err) = client_state.send_packet(&mut stream, UploadPacket::ID, upload_packet_encode) {
            warn!("Failed to send list packet! ({})", err);
        };
    }
 
    thread::sleep(Duration::from_secs(5));
}