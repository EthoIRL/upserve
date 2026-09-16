use std::io::Error;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum TcpServerError {
    #[error("Failed to bind to a local address! ({0})")]
    BindError(#[from] Error),
}
