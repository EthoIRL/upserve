use bitcode::{Decode, Encode};
use serde::{Deserialize, Serialize};
use crate::network::packet::PacketInfo;

#[derive(Serialize, Deserialize, Decode, Encode)]
pub struct DeletePacket {
    pub id: String
}

impl PacketInfo for DeletePacket {
    const ID: u8 = 0x02;
}

impl DeletePacket {
    pub fn new(id: String) -> Self {
        Self {
            id,
        }
    }
}