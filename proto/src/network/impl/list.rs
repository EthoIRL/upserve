use bitcode::{Decode, Encode};
use serde::{Deserialize, Serialize};
use crate::network::packet::PacketInfo;

#[derive(Serialize, Deserialize, Decode, Encode)]
pub struct ListPacket {
    pub content: Vec<Metadata>
}

#[derive(Serialize, Deserialize, Decode, Encode)]
pub struct Metadata {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub upload_date: i64,
    pub size: u64
}

impl PacketInfo for ListPacket {
    const ID: u8 = 0x03;
}

impl ListPacket {
    pub fn new(content: Vec<Metadata>) -> Self {
        Self {
            content
        }
    }
}