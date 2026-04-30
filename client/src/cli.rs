use std::path::PathBuf;
use clap_derive::{Parser, Subcommand};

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
    /// [REMOTE] Add a file or directory to UpServe remote server
    Upload {
        /// Path to file ["D:/videos/01-12-44.mp4", "./image.jpg", or "D:/Programming/config.txt"]
        paths: Vec<PathBuf>,
    },

    /// [REMOTE] Deletes a file from the remote UpServe server
    Delete {
        /// Identifier/ID for file ["Pum3h9", "aW40G1"]
        target: String,
    },

    /// List all uploaded files
    List,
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