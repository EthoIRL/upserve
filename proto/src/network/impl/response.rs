use crate::network::packet::PacketInfo;
use bitcode::{Decode, Encode};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Decode, Encode)]
pub struct UploadResponsePacket {
    pub key: u32,
    pub id: String,
}

impl PacketInfo for UploadResponsePacket {
    const ID: u8 = 0x06;
}
