use crate::data::config::ClientConfig;
use crate::utils::zip::ZipError;
use proto::data::state::{Connection, State};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use thiserror::Error;

pub trait Command {
    fn handle(
        &self,
        connection: &mut Connection,
        state: &Arc<State<ClientConfig>>,
    ) -> Result<(), CommandError>;
}

#[derive(Error, Debug)]
pub enum CommandError {
    #[error("Disk interaction failed ({0})")]
    Disk(#[from] io::Error),

    #[error(transparent)]
    Upload(#[from] UploadError),
}

#[derive(Error, Debug)]
pub enum UploadError {
    #[error("Couldn't determine filename ({0})")]
    Name(PathBuf),

    #[error(transparent)]
    Zip(#[from] ZipError),
}
