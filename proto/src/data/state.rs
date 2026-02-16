use aes::cipher::KeyInit;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use aes_gcm::{Aes256Gcm, Key};
use rand::Rng;
use rand::rngs::StdRng;

pub struct State<T: Serialize + for<'a> Deserialize<'a> + Default>  {
    pub running: AtomicBool,
    pub config: T,

    pub send_sequence: AtomicU64,
    
    pub atomic_nonce: AtomicNonce,
    // pub nonce_sequence: AtomicU64,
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
            atomic_nonce: AtomicNonce::new(),
            cipher
        }
    }

    pub fn generate_packet_sequence(&self) -> u64 {
        self.send_sequence.fetch_add(1, Ordering::Relaxed)
    }
}