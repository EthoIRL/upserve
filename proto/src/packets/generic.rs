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

impl ListPacket {
    pub fn new(meta_data: Vec<ContentMetadata>) -> Self {
        Self {
            meta_data
        }
    }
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
    pub id: String
}

impl GenericPacket for DeletePacket {
    const ID: u8 = 0x03;
}

impl DeletePacket {
    pub fn new(id: String) -> Self {
        Self {
            id,
        }
    }
}

#[derive(Serialize, Deserialize, Decode, Encode, Clone, Debug)]
pub struct ContentMetadata {
    pub id: String,
    pub name: String,
    pub ext: String,
    pub size: u32,
    pub length: Option<u32>,
    pub r#type: ContentType,
    pub mime_type: String,
    pub upload_date: i64
}

#[derive(Serialize, Deserialize, Decode, Encode, Clone, Debug)]
pub enum ContentType {
    Video,
    Image,
    Audio,
    Text,
    Other
}

#[derive(Serialize, Deserialize, Decode, Encode, Clone, Debug)]
pub struct GenericResponsePacket {
    pub r#type: ResponseType,
    pub message: String
}

impl GenericPacket for GenericResponsePacket {
    const ID: u8 = 0x04;
}

impl GenericResponsePacket {
    pub fn new(r#type: ResponseType, message: String) -> Self {
        Self {
            r#type,
            message,
        }
    }
    
    pub fn ok() -> Self {
        Self {
            r#type: ResponseType::Ok,
            message: String::default(),
        }
    }

    pub fn error(message: String) -> Self {
        Self {
            r#type: ResponseType::Error,
            message,
        }
    }
}

#[derive(Serialize, Deserialize, Decode, Encode, Clone, Debug, PartialOrd, PartialEq)]
pub enum ResponseType {
    Ok,
    Error
}