use crate::data::config::Secret;
use crate::network::packet::{Challenge, HeaderPacket, PacketInfo};
use aes::cipher::KeyInit;
use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, Error, Key, Nonce};
use chrono::Utc;
use rand::Rng;
use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::ErrorKind;
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use std::{io, thread};
use thiserror::Error;
use tracing::{info, warn};

pub struct State<T: Serialize + for<'a> Deserialize<'a> + Default + Clone> {
    pub running: AtomicBool,
    pub config: T,

    pub cipher: Aes256Gcm,
}

pub struct AtomicNonce {
    pub head: u64,
    pub tail: u32,
}

pub struct Connection {
    pub stream: TcpStream,
    pub packet_sequence: u64,
    pub atomic_nonce: AtomicNonce,
}

impl Connection {
    pub fn new(stream: TcpStream) -> Self {
        Self {
            stream,
            packet_sequence: 0,
            atomic_nonce: AtomicNonce::new(),
        }
    }

    pub fn create_sibling(&self) -> io::Result<Self> {
        let stream =
            TcpStream::connect_timeout(&self.stream.peer_addr()?, Duration::from_secs(15))?;

        stream.set_read_timeout(self.stream.read_timeout()?)?;
        stream.set_write_timeout(self.stream.write_timeout()?)?;
        stream.set_nodelay(self.stream.nodelay()?)?;

        Ok(Self::new(stream))
    }

    pub fn send_packet<
        P: PacketInfo + bitcode::Encode,
        T: Serialize + for<'a> Deserialize<'a> + Default + Clone,
    >(
        &mut self,
        state: &State<T>,
        packet: P,
    ) -> Result<(), SendError> {
        self.send_raw_packet(state, P::ID, bitcode::encode(&packet))
    }

    pub fn send_raw_packet<T: Serialize + for<'a> Deserialize<'a> + Default + Clone>(
        &mut self,
        state: &State<T>,
        packet_id: u8,
        packet_data: Vec<u8>,
    ) -> Result<(), SendError> {
        let nonce_bytes = &self.atomic_nonce.generate();
        let nonce = Nonce::from_slice(nonce_bytes);

        let challenge = Challenge::new(self.packet_sequence);
        self.packet_sequence = self.packet_sequence.wrapping_add(1);

        let packet_payload = Payload {
            msg: &packet_data,
            aad: &challenge.encode(),
        };

        let encrypted_data = state.cipher.encrypt(nonce, packet_payload)?;

        HeaderPacket::new(packet_id, *nonce_bytes, encrypted_data, challenge)
            .send(&mut self.stream)?;

        Ok(())
    }
}

impl AtomicNonce {
    pub fn new() -> Self {
        let mut rng: StdRng = rand::make_rng();

        Self {
            head: rng.next_u64(),
            tail: rng.next_u32(),
        }
    }

    pub fn generate(&mut self) -> [u8; 12] {
        self.head = self.head.wrapping_add(1);
        self.tail = self.tail.wrapping_add(1);

        let mut nonce = [0u8; 12];

        nonce[0..8].copy_from_slice(&self.head.to_le_bytes());
        nonce[8..12].copy_from_slice(&self.tail.to_le_bytes());

        nonce
    }
}

#[derive(Error, Debug)]
pub enum SendError {
    #[error("Failed to send data over the network ({0})")]
    Network(#[from] io::Error),
    #[error("Failed to encrypt data")]
    Crypto,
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

    #[error(
        "Failed to decrypt packet payload! (Bad password, corruption, or malicious intent unknown?)"
    )]
    Decryption,

    #[error(
        "Packet took way too long; Replay attack or malformed packet? (Elapsed: {0}, Max: {1})"
    )]
    Timing(i64, i64),

    #[error("Packet sequence mismatch! (Server: {0}, Client: {1})")]
    Sequence(u64, u64),

    #[error("Remote bound connection has disconnected")]
    Disconnection,
}

impl From<aes_gcm::Error> for SendError {
    fn from(_: Error) -> Self {
        Self::Crypto
    }
}

impl<T: Serialize + for<'a> Deserialize<'a> + Default + Clone + Secret> State<T> {
    pub fn new(config: T) -> Self {
        Self {
            running: AtomicBool::new(true),
            cipher: Self::make_cipher(&config.get_secret()),
            config,
        }
    }

    pub fn create_sibling(&self) -> Self {
        Self {
            running: AtomicBool::new(true),
            cipher: Self::make_cipher(&self.config.get_secret()),
            config: self.config.clone(),
        }
    }

    pub fn make_cipher(shared_secret: &str) -> Aes256Gcm {
        let mut sha_hasher = Sha256::new();
        sha_hasher.update(shared_secret.as_bytes());

        let secret_hash = sha_hasher.finalize();
        let aes_gcm_key = Key::<Aes256Gcm>::from_slice(&secret_hash);

        Aes256Gcm::new(aes_gcm_key)
    }

    pub fn poll_packet(
        &self,
        connection: &mut Connection,
        buffer: &mut [u8; 4],
        packet: &mut HeaderPacket,
    ) -> Result<Vec<u8>, PollError> {
        // After 1000ms in between sending and receiving has passed do not accept packet
        const DO_NOT_ACCEPT_MS: i64 = 1000;

        if !self.running.load(Ordering::Relaxed) {
            return Err(PollError::Shutdown);
        }

        if let Err(err) = HeaderPacket::read(packet, &mut connection.stream, buffer) {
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

        match self.cipher.decrypt(nonce, packet_payload) {
            Err(_) => Err(PollError::Decryption),
            Ok(decrypted_data) => {
                // I'm assuming if the data was decrypted successfully this also authenticates the AAD Message.

                let now = Utc::now().timestamp_millis();

                let packet_time = packet
                    .challenge
                    .timestamp
                    .checked_sub(now)
                    .unwrap_or(i64::MAX);

                if packet_time.abs() > DO_NOT_ACCEPT_MS {
                    return Err(PollError::Timing(packet_time.abs(), DO_NOT_ACCEPT_MS));
                }

                if connection.packet_sequence != packet.challenge.packet_sequence {
                    return Err(PollError::Sequence(
                        connection.packet_sequence,
                        packet.challenge.packet_sequence,
                    ));
                }
                connection.packet_sequence = connection.packet_sequence.wrapping_add(1);

                Ok(decrypted_data)
            }
        }
    }

    pub fn generic_connection<H>(&self, connection: &mut Connection, mut handle: H)
    where
        H: FnMut(&mut Connection, u8, Vec<u8>) -> bool + Send + Sync,
    {
        let mut buffer: [u8; 4] = [0u8; 4];
        let mut packet = HeaderPacket::default();

        loop {
            match self.poll_packet(connection, &mut buffer, &mut packet) {
                Ok(data) => {
                    if !handle(connection, packet.id, data) {
                        break;
                    }
                }
                Err(err) => match err {
                    PollError::IoBlock => {
                        continue;
                    }
                    PollError::Disconnection => {
                        if let Ok(remote) = connection.stream.peer_addr() {
                            info!(
                                "[{}:{}] Client disconnected forcefully from the server",
                                remote.ip(),
                                remote.port()
                            );
                        }
                        break;
                    }
                    generic => {
                        warn!("{}", generic);
                        return;
                    }
                },
            }
        }
    }
}
