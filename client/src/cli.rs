use clap_derive::{Parser, Subcommand};
use crate::commands::delete::DeleteCommand;
use crate::commands::list::ListCommand;
use crate::commands::upload::UploadCommand;

#[derive(Debug, Subcommand)]
#[command(
    version = "",
    infer_subcommands = true,
    disable_version_flag = true,
    propagate_version = false,
    disable_help_subcommand = true,
    arg_required_else_help = true
)]
pub enum Commands {
    /// [REMOTE] Add a file(s) to UpServe remote server
    Upload(UploadCommand),

    /// [REMOTE] Deletes a file from the remote UpServe server
    Delete(DeleteCommand),

    /// List all uploaded files
    List(ListCommand),
}

#[derive(Debug, Parser)]
#[command(
    name = "UpServe - EthoIRL",
    version = "",
    infer_subcommands = true,
    disable_version_flag = true,
    propagate_version = false,
    disable_help_subcommand = true,
    arg_required_else_help = true
)]
pub struct ApplicationArguments {
    #[command(subcommand)]
    pub command: Option<Commands>,
}