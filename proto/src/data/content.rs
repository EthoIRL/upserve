use bitcode::{Decode, Encode};
use serde::{Deserialize, Serialize};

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