use bitcode::{Decode, Encode};
use serde::{Deserialize, Serialize};
use crate::network::packet::PacketInfo;

#[derive(Serialize, Deserialize, Decode, Encode)]
pub struct UploadResponsePacket {
    pub timed_key: u32,
    pub id: String
}

impl PacketInfo for UploadResponsePacket {
    const ID: u8 = 0x06;
}