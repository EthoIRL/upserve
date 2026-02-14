use aes::cipher::KeyInit;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use aes_gcm::{Aes256Gcm, Key};

pub struct State<T: Serialize + for<'a> Deserialize<'a> + Default>  {
    pub running: AtomicBool,
    pub config: T,

    pub send_sequence: AtomicU64,
    pub nonce_sequence: AtomicU64,
    pub cipher: Aes256Gcm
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
            send_sequence: AtomicU64::new(0),
            nonce_sequence: AtomicU64::new(0),
            cipher
        }
    }
    
    pub fn generate_nonce(&self) -> [u8; 12] {
        let nonce_sequence = self.nonce_sequence.fetch_add(1, Ordering::Relaxed);

        let mut nonce_data = [127u8; 12];
        nonce_data[4..].copy_from_slice(&nonce_sequence.to_le_bytes());
        
        nonce_data
    }

    pub fn generate_packet_sequence(&self) -> u64 {
        self.send_sequence.fetch_add(1, Ordering::Relaxed)
    }
}