use bitcode::{Decode, Encode};
use serde::{Deserialize, Serialize};
use crate::network::packet::PacketInfo;

#[derive(Serialize, Deserialize, Decode, Encode)]
pub struct UploadRequestPacket {
    pub name: String,

    pub hash: u128,
    pub chunks: Vec<u64>,
    
    pub size: u64
}

impl PacketInfo for UploadRequestPacket {
    const ID: u8 = 0x05;
}