use bitcode::{Decode, Encode};
use serde::{Deserialize, Serialize};
use crate::network::packet::PacketInfo;

#[derive(Serialize, Deserialize, Decode, Encode)]
pub struct ChunkPacket {
    pub timed_key: u32,
    pub id: u32,
    pub data: Vec<u8>
}

impl PacketInfo for ChunkPacket {
    const ID: u8 = 0x01;
}