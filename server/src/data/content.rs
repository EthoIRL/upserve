use bitcode::{Decode, Encode};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Decode, Encode, Clone, Debug)]
pub struct Content {
    pub hash: u128,
    pub chunks: Vec<u64>,
    
    pub id: String,
    pub name: String,
    pub r#type: Option<ContentType>,
    pub mime: Option<String>,

    pub upload_date: i64,
    pub size: u64,
    
    pub timed_key: Option<u32>
}

#[derive(Serialize, Deserialize, Decode, Encode, Clone, Debug)]
pub enum ContentType {
    Video,
    Image,
    Audio,
    Text,
    Other
}