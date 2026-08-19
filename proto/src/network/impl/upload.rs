use bitcode::{Decode, Encode};
use serde::{Deserialize, Serialize};
use crate::data::content::ContentMetadata;
use crate::network::packet::PacketInfo;

#[derive(Serialize, Deserialize, Decode, Encode, Debug)]
pub struct UploadPacket {
    pub meta_data: ContentMetadata,

    pub file_hash: u64,

    pub chunk: u32,
    pub total_chunks: u32,
    pub chunk_hash: u64,

    pub chunk_data: Vec<u8>
}

impl PacketInfo for UploadPacket {
    const ID: u8 = 0x02;
}