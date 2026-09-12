use chrono::Utc;
use std::fmt::{Display, Formatter};
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::{io, slice};

// 2^22 or ~4.2 Mb Maximum data size for a singular packet
const MAX_PACKET_SIZE: u32 = 4194304;

pub struct HeaderPacket {
    pub id: u8,
    pub nonce: [u8; 12],
    pub data: Vec<u8>,
    pub challenge: Challenge,
}

impl Default for HeaderPacket {
    fn default() -> Self {
        Self {
            id: 255,
            nonce: [255u8; 12],
            data: Vec::new(),
            challenge: Challenge::default(),
        }
    }
}

impl Display for HeaderPacket {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Id: {}, Nonce: {}, Data Length: {}, Data: {}, ",
            self.id,
            hex::encode_upper(self.nonce),
            self.data.len(),
            hex::encode_upper(&self.data)
        )?;
        self.challenge.fmt(f)
    }
}

pub trait PacketInfo {
    const ID: u8;
}

impl HeaderPacket {
    pub fn new(id: u8, nonce: [u8; 12], data: Vec<u8>, challenge: Challenge) -> Self {
        Self {
            id,
            nonce,
            data,
            challenge,
        }
    }

    pub fn read(
        &mut self,
        stream: &mut TcpStream,
        length_buffer: &mut [u8; 4],
    ) -> Result<(), io::Error> {
        stream.read_exact(length_buffer)?;
        let data_length = u32::from_le_bytes(*length_buffer);

        if data_length > MAX_PACKET_SIZE {
            return Err(io::Error::new(
                ErrorKind::FileTooLarge,
                "Inbound packet requested data length was too large!",
            ));
        }

        stream.read_exact(slice::from_mut(&mut self.id))?;
        stream.read_exact(&mut self.nonce)?;

        let mut buffer = vec![0u8; data_length as usize];
        if data_length > 0 {
            stream.read_exact(&mut buffer)?;
        }
        self.data = buffer;

        self.challenge = Challenge::extract(stream)?;

        Ok(())
    }

    pub fn send(&self, stream: &mut TcpStream) -> Result<(), io::Error> {
        let data_length = u32::to_le_bytes(self.data.len() as u32);

        stream.write_all(&data_length)?;
        stream.write_all(&[self.id])?;
        stream.write_all(&self.nonce)?;

        if !self.data.is_empty() {
            stream.write_all(&self.data)?;
        }

        stream.write_all(&self.challenge.encode())?;

        stream.flush()?;

        Ok(())
    }
}

#[derive(Debug)]
pub struct Challenge {
    pub timestamp: i64,
    pub packet_sequence: u64,
}

impl Default for Challenge {
    fn default() -> Self {
        Self {
            timestamp: i64::MAX,
            packet_sequence: u64::MAX,
        }
    }
}

impl Display for Challenge {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Timestamp: {}, Sequence: {}",
            self.timestamp, self.packet_sequence
        )
    }
}

impl Challenge {
    pub fn new(packet_sequence: u64) -> Self {
        Self {
            timestamp: Utc::now().timestamp_millis(),
            packet_sequence,
        }
    }

    pub fn extract(stream: &mut TcpStream) -> Result<Challenge, io::Error> {
        let mut buffer: [u8; 8] = [0u8; 8];

        stream.read_exact(&mut buffer)?;
        let timestamp = i64::from_le_bytes(buffer);

        stream.read_exact(&mut buffer)?;
        let packet_sequence = u64::from_le_bytes(buffer);

        Ok(Challenge {
            timestamp,
            packet_sequence,
        })
    }

    pub fn generate(packet_sequence: u64) -> Vec<u8> {
        let mut buffer = Vec::new();

        let time = Utc::now().timestamp_millis().to_le_bytes();

        buffer.extend_from_slice(&time);
        buffer.extend_from_slice(&packet_sequence.to_le_bytes());

        buffer
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut buffer = Vec::new();

        buffer.extend_from_slice(&self.timestamp.to_le_bytes());
        buffer.extend_from_slice(&self.packet_sequence.to_le_bytes());

        buffer
    }
}
