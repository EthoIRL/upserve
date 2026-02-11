use std::sync::Arc;
use std::sync::atomic::Ordering;
use serde::{Deserialize, Serialize};
use tracing::info;
use crate::data::state::State;

pub mod packets;
pub mod data;

pub fn setup_exit_handler<T: Serialize + for<'a> Deserialize<'a> + Default + Send + Sync + 'static>(client_state: Arc<State<T>>) {
    ctrlc::set_handler(move || {
        client_state.running.store(false, Ordering::SeqCst);
        info!("Shutting down gracefully...");
    }).expect("Error setting Ctrl-C handler");
}