use bitcode::{Decode, Encode};
use serde::{Deserialize, Serialize};

pub trait GenericPacket {
    const ID: u8;
}

#[derive(Serialize, Deserialize, Decode, Encode)]
pub struct ListPacket {
    pub meta_data: Vec<ContentMetadata>
}

impl GenericPacket for ListPacket {
    const ID: u8 = 0x01;
}

#[derive(Serialize, Deserialize, Decode, Encode, Debug)]
pub struct UploadPacket {
    pub meta_data: ContentMetadata,

    pub file_hash: u64,

    pub chunk: u32,
    pub total_chunks: u32,
    pub chunk_hash: u64,

    pub chunk_data: Vec<u8>
}

impl GenericPacket for UploadPacket {
    const ID: u8 = 0x02;
}

#[derive(Serialize, Deserialize, Decode, Encode)]
pub struct DeletePacket {
    pub id: Option<[u8; 3]>,

    // Lossy, may not work if duplicate names are present
    pub name: Option<String>
}

impl GenericPacket for DeletePacket {
    const ID: u8 = 0x03;
}

#[derive(Serialize, Deserialize, Decode, Encode, Clone, Debug)]
pub struct ContentMetadata {
    pub id: [u8; 3],
    pub name: String,
    pub ext: String,
    pub size: u32,
    pub length: Option<u32>,
    pub metadata: Option<MetaData>,
    pub r#type: ContentType,
    pub upload_date: i64
}

#[derive(Serialize, Deserialize, Decode, Encode, Clone, Debug)]
pub enum ContentType {
    Video,
    Image,
    Other
}

#[derive(Serialize, Deserialize, Decode, Encode, Clone, Debug)]
pub struct MetaData {
    pub width: Option<u32>,
    pub height: Option<u32>
}