use rand::RngExt;
use rand::rngs::StdRng;

pub mod network;
pub mod data;

pub const CHUNK_SIZE: u64 = 65536;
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