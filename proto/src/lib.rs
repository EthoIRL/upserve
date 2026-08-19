use std::sync::Arc;
use std::sync::atomic::Ordering;
use rand::RngExt;
use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};
use tracing::info;
use crate::data::state::State;

pub mod network;
pub mod data;

pub const CHUNK_SIZE: usize = 2_usize.pow(16);
pub const ALLOWED_CHARACTERS: &str = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ.-_~+,*;:@";

pub fn generate_id(characters: &str, length: usize) -> String {
    let mut rand: StdRng = rand::make_rng();

    let mut random_id = String::with_capacity(length);

    for index in 0..length {
        let char_index = rand.random_range(0..characters.len());

        random_id.insert(index, characters.chars().nth(char_index)
            .expect("Failed to extract char from allowed character set during id generation."));
    }

    random_id
}

pub fn setup_exit_handler<T: Serialize + for<'a> Deserialize<'a> + Default + Send + Sync + 'static>(client_state: Arc<State<T>>) {
    ctrlc::set_handler(move || {
        client_state.running.store(false, Ordering::SeqCst);
        info!("Shutting down gracefully...");
    }).expect("Error setting Ctrl-C handler");
}