pub mod data;
pub mod network;

pub const CHUNK_SIZE: u64 = 65536;
pub const ALLOWED_CHARACTERS: &str =
    "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ-._~!$&'()*+,;=:@%";
