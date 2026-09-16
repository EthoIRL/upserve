use crate::data::database::FileError;
use proto::data::state::SendError;
use std::sync::PoisonError;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum GenericError {
    #[error("Failed to obtain read/write access to the internal database")]
    Database,

    #[error("Failed to send packet ({0})")]
    Packet(#[from] SendError),

    #[error("Failed to decode packet ({0})")]
    Decode(#[from] bitcode::Error),

    #[error(transparent)]
    Delete(#[from] DeleteError),

    #[error(transparent)]
    Upload(#[from] UploadError),

    #[error("Client sent an unknown packet id ({0})")]
    Unknown(u8),
}

impl<T> From<PoisonError<T>> for GenericError {
    fn from(_: PoisonError<T>) -> Self {
        Self::Database
    }
}

#[derive(Error, Debug)]
pub enum UploadError {
    #[error("Chunk is not the right size! What are you doing?")]
    ChunkSizeUnexpected,
    
    #[error("Unknown or invalid key ({0})")]
    BadKey(u32),

    #[error("Upload has timed out")]
    Timeout,
    
    #[error("Media with the associated hash already exists")]
    Duplicate,

    #[error("File is too big (Max: {0}mb)")]
    TooBig(u64),

    #[error("Corrupted or invalid max chunks needed! (Server: {0}+1 Client: {1})")]
    ChunkMismatch(u32, u32),

    #[error("Chunk remote chunk hash does not match computed (S:{0} != C:{1})")]
    CorruptChunk(u64, u64),

    #[error("Mime already computed! What are you doing?")]
    MimeAlreadyComputed,
    
    #[error("Chunk failed to save to disk")]
    ChunkFailure(FileError),

    #[error("Couldn't delete media from disk")]
    DeletionFailure(FileError),

    #[error("Couldn't fetch media from disk")]
    FetchFailure(FileError),

    #[error("Corruption occurred in an unknown location")]
    Corruption,

    #[error("File hash does not match (S:{0} != C:{1})")]
    Hash(u128, u128),
}

#[derive(Error, Debug)]
pub enum DeleteError {
    #[error("Couldn't any media associated with the id")]
    Id,

    #[error("Couldn't delete media from disk")]
    DeletionFailure(FileError),
}
