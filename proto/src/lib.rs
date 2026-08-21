use rand::RngExt;
use rand::rngs::StdRng;

pub mod network;
pub mod data;

pub const CHUNK_SIZE: u64 = 65536;
pub const ALLOWED_CHARACTERS: &str = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ-._~!$&'()*+,;=:@%";
