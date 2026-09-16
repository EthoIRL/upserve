use crate::network::packet::PacketInfo;
use bitcode::{Decode, Encode};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Decode, Encode)]
pub struct ChunkPacket {
    pub key: u32,
    pub id: u32,
    pub data: Vec<u8>,
}

impl PacketInfo for ChunkPacket {
    const ID: u8 = 0x01;
}
