use bitcode::{Decode, Encode};
use serde::{Deserialize, Serialize};

pub trait GenericPacket {
    const ID: u8;
}

#[derive(Serialize, Deserialize, Decode, Encode)]
pub struct ListPacket<'k> {
    #[serde(borrow)]
    pub meta_data: Vec<ContentMetadata<'k>>
}

impl<'k> GenericPacket for ListPacket<'k> {
    const ID: u8 = 0x01;
}

#[derive(Serialize, Deserialize, Decode, Encode)]
pub struct UploadPacket<'k> {
    #[serde(borrow)]
    pub meta_data: ContentMetadata<'k>,

    pub file_hash: u64,

    pub chunk: u32,
    pub total_chunks: u32,
    pub chunk_hash: u64,

    pub chunk_data: Vec<u8>
}

impl<'k> GenericPacket for UploadPacket<'k> {
    const ID: u8 = 0x02;
}

#[derive(Serialize, Deserialize, Decode, Encode)]
pub struct DeletePacket<'k> {
    pub id: Option<[u8; 3]>,

    // Lossy, may not work if duplicate names are present
    pub name: Option<&'k str>
}

impl<'k> GenericPacket for DeletePacket<'k> {
    const ID: u8 = 0x03;
}

#[derive(Serialize, Deserialize, Decode, Encode, Clone)]
pub struct ContentMetadata<'k> {
    pub id: [u8; 3],
    pub name: &'k str,
    pub ext: &'k str,
    pub size: u32,
    pub length: Option<u32>,
    pub metadata: Option<MetaData>,
    pub r#type: ContentType,
    pub upload_date: i64
}

#[derive(Serialize, Deserialize, Decode, Encode, Clone)]
pub enum ContentType {
    Video,
    Image,
    Other
}

#[derive(Serialize, Deserialize, Decode, Encode, Clone)]
pub struct MetaData {
    pub width: Option<u32>,
    pub height: Option<u32>
}