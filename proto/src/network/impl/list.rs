use bitcode::{Decode, Encode};
use serde::{Deserialize, Serialize};
use crate::network::packet::PacketInfo;

// #[derive(Serialize, Deserialize, Decode, Encode)]
// pub struct ListPacket {
//     pub meta_data: Vec<ContentMetadata>
// }
// 
// impl PacketInfo for ListPacket {
//     const ID: u8 = 0x03;
// }
// 
// impl ListPacket {
//     pub fn new(meta_data: Vec<ContentMetadata>) -> Self {
//         Self {
//             meta_data
//         }
//     }
// }