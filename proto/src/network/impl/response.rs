use bitcode::{Decode, Encode};
use serde::{Deserialize, Serialize};
use crate::network::packet::PacketInfo;

#[derive(Serialize, Deserialize, Decode, Encode, Clone, Debug)]
pub struct GenericResponsePacket {
    pub r#type: ResponseType,
    pub message: String
}

impl PacketInfo for GenericResponsePacket {
    const ID: u8 = 0x04;
}

impl GenericResponsePacket {
    pub fn new(r#type: ResponseType, message: String) -> Self {
        Self {
            r#type,
            message,
        }
    }

    pub fn ok() -> Self {
        Self {
            r#type: ResponseType::Ok,
            message: String::default(),
        }
    }

    pub fn error(message: String) -> Self {
        Self {
            r#type: ResponseType::Error,
            message,
        }
    }
}

#[derive(Serialize, Deserialize, Decode, Encode, Clone, Debug, PartialOrd, PartialEq)]
pub enum ResponseType {
    Ok,
    Error
}