use std::{io, thread};
use std::io::ErrorKind;
use std::net::TcpStream;
use aes::cipher::KeyInit;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::Duration;
use aes_gcm::{Aes256Gcm, Error, Key, Nonce};
use aes_gcm::aead::{Aead, Payload};
use chrono::Utc;
use rand::Rng;
use rand::rngs::StdRng;
use thiserror::Error;
use tracing::{info, warn};
use crate::packets::generic::GenericPacket;
use crate::packets::packet::{Challenge, HeaderPacket};

pub struct State<T: Serialize + for<'a> Deserialize<'a> + Default> {
    pub running: AtomicBool,
    pub config: T,

    pub atomic_nonce: AtomicNonce,
    pub cipher: Aes256Gcm
}

pub struct AtomicNonce {
    pub head: AtomicU64,
    pub tail: AtomicU32
} 

impl AtomicNonce {
    pub fn new() -> Self {
        let mut rng: StdRng = rand::make_rng();
        
        Self {
            head: AtomicU64::new(rng.next_u64()),
            tail: AtomicU32::new(rng.next_u32())
        }
    }
    
    pub fn generate(&self) -> [u8; 12] {
        let nonce_head = self.head.fetch_add(1, Ordering::Relaxed)
            .to_le_bytes();
        let nonce_tail = self.tail.fetch_add(1, Ordering::Relaxed)
            .to_le_bytes();
        
        let mut nonce = [0u8; 12];
        
        nonce[0..8].copy_from_slice(&nonce_head);
        nonce[8..12].copy_from_slice(&nonce_tail);
        
        nonce
    } 
}

#[derive(Error, Debug)]
pub enum SendError {
    #[error("Failed to send data over the network ({0})")]
    Network(#[from] io::Error),
    #[error("Failed to encrypt data")]
    Crypto
}

#[derive(Error, Debug)]
pub enum PollError {
    #[error("Program requested listener thread to shutdown")]
    Shutdown,

    #[error("Nonblocking read requesting block")]
    IoBlock,

    #[error("Remote bound connection has been reset forcibly")]
    ConnectionReset,

    #[error("Unknown I/O bound error occurred! ({0})")]
    Unknown(#[from] io::Error),

    #[error("Failed to decrypt packet payload! (Bad password, corruption, or malicious intent unknown?)")]
    Decryption,

    #[error("Packet took way too long; Replay attack or malformed packet? (Elapsed: {0}, Max: {1})")]
    Timing(i64, i64),

    #[error("Packet sequence mismatch! (Server: {0}, Client: {1})")]
    Sequence(u64, u64),

    #[error("Remote bound connection has disconnected")]
    Disconnection
}

impl From<aes_gcm::Error> for SendError {
    fn from(_: Error) -> Self {
        Self::Crypto
    }
}

impl<T: Serialize + for<'a> Deserialize<'a> + Default> State<T> {
    pub fn new(config: T, shared_secret: String) -> Self {
        let mut sha_hasher = Sha256::new();
        sha_hasher.update(shared_secret.as_bytes());

        let secret_hash = sha_hasher.finalize();
        let aes_gcm_key = Key::<Aes256Gcm>::from_slice(&secret_hash);

        let cipher = Aes256Gcm::new(aes_gcm_key);

        State {
            running: AtomicBool::new(true),
            config,
            atomic_nonce: AtomicNonce::new(),
            cipher
        }
    }
    
    pub fn send_packet<P: GenericPacket + bitcode::Encode>(&self, packet: P, stream: &mut TcpStream, packet_sequence: &mut u64) -> Result<(), SendError> {
        self.send_raw_packet(stream, P::ID, bitcode::encode(&packet), packet_sequence)
    }
    
    pub fn send_raw_packet(&self, stream: &mut TcpStream, packet_id: u8, packet_data: Vec<u8>, packet_sequence: &mut u64) -> Result<(), SendError> {
        let nonce_bytes = &self.atomic_nonce.generate();
        let nonce = Nonce::from_slice(nonce_bytes);
        
        let challenge = Challenge::new(*packet_sequence);
        *packet_sequence += 1;

        let packet_payload = Payload {
            msg: &packet_data,
            aad: &challenge.encode(),
        };
        
        let encrypted_data = self.cipher.encrypt(&nonce, packet_payload)?;
        
        HeaderPacket::new(packet_id, *nonce_bytes, encrypted_data, challenge)
            .send(stream)?;
        
        Ok(())
    }

    pub fn poll_packet(&self,
        stream: &mut TcpStream,
        buffer: &mut [u8; 4],
        packet: &mut HeaderPacket,
        packet_sequence: &mut u64
    ) -> Result<Vec<u8>, PollError> {
        // After 350ms in between sending and receiving has passed do not accept packet
        const DO_NOT_ACCEPT_MS: i64 = 350;

        if !self.running.load(Ordering::Relaxed) {
            return Err(PollError::Shutdown);
        }

        if let Err(err) = HeaderPacket::read(packet, stream, buffer) {
            if err.kind() == ErrorKind::WouldBlock {
                thread::sleep(Duration::from_millis(10));
                return Err(PollError::IoBlock);
            }

            if err.kind() == ErrorKind::ConnectionReset {
                return Err(PollError::ConnectionReset);
            }

            if err.kind() == ErrorKind::UnexpectedEof {
                return Err(PollError::Disconnection);
            }

            return Err(PollError::Unknown(err));
        }

        // info!("Incoming: [{}]", packet);

        let nonce = Nonce::from_slice(&packet.nonce);

        let packet_payload = Payload {
            msg: &packet.data,
            aad: &packet.challenge.encode(),
        };

        match self.cipher.decrypt(&nonce, packet_payload) {
            Err(_) => {
                Err(PollError::Decryption)
            },
            Ok(decrypted_data) => {
                // I'm assuming if the data was decrypted successfully this also authenticates the AAD Message.

                let now = Utc::now()
                    .timestamp_millis();

                let packet_time = packet.challenge.timestamp
                    .checked_sub(now).
                    unwrap_or(i64::MAX);

                if packet_time.abs() > DO_NOT_ACCEPT_MS {
                    return Err(PollError::Timing(packet_time.abs(), DO_NOT_ACCEPT_MS));
                }

                if *packet_sequence != packet.challenge.packet_sequence {
                    return Err(PollError::Sequence(*packet_sequence, packet.challenge.packet_sequence));
                }
                *packet_sequence += 1;

                Ok(decrypted_data)
            }
        }
    }

    pub fn generic_connection<H>(&self, mut stream: TcpStream, mut handle: H)
    where
        H: FnMut(&mut TcpStream, u8, Vec<u8>) -> bool + Send + Sync,
    {
        let mut buffer: [u8; 4] = [0u8; 4];
        let mut packet = HeaderPacket::default();

        let mut packet_sequence: u64 = 0;

        loop {
            match self.poll_packet(&mut stream, &mut buffer, &mut packet, &mut packet_sequence) {
                Ok(data) => {
                    if !handle(&mut stream, packet.id, data) {
                        break;
                    }
                },
                Err(err) => {
                    match err {
                        PollError::IoBlock => {
                            continue;
                        }
                        PollError::Disconnection => {
                            if let Ok(remote) = stream.peer_addr() {
                                info!("[{}:{}] Client disconnected forcefully from the server", remote.ip(), remote.port());
                            }
                            break;
                        },
                        generic => {
                            warn!("{}", generic);
                            return;
                        }
                    }
                }
            }
        }
    }
}