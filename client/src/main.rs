use crate::cli::{ApplicationArguments, Commands};
use crate::commands::command::Command;
use crate::data::config::ClientConfig;
use clap::Parser;
use proto::data::config;
use proto::data::state::{Connection, State};
use std::env;
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tracing::{error, info, warn};
use tracing_subscriber::FmtSubscriber;

mod cli;
pub mod commands;
pub mod data;
pub mod utils;

fn main() {
    println!(
        r#"
                                                                                -###
### ####         ####                                                  -#####--#### 
 ##  ##         ##  #                                         -#####-      ####. +# 
 ##  ##  #####  ###    ###  ### # ## ##  ###         -#####-           ### ##    #  
 ##  ##   ## ##  ###  ## ##  #### ## ## ## ##    ##+               .##. ##.     #   
 ##  ##   ## ##   ### #####  ##    ###  #####       .##         ###   ##       ##   
 ##  ##   ## ## #  ## ##     ##    ###  ##              ##+ -##    ##          #    
  ####    ####  ####   #### ####    #    ####              #     ##           #     
          ##                                               #+  ##            ##     
                                                            # ## .##         #      
     Internet payload delivery service                      # #  .##+#+     #       
     Version: 0.2.0                                         ##-##      ##- ##       
                                                             #.           ##        
"#
    );
    tracing::subscriber::set_global_default(FmtSubscriber::new())
        .expect("Failed to set default tracing subscriber.");

    let args = ApplicationArguments::parse();

    let home = match env::home_dir() {
        Some(home) => home,
        None => {
            error!(
                "Couldn't find home directory, see https://doc.rust-lang.org/std/env/fn.home_dir.html"
            );
            return;
        }
    };

    if !home.join(".config").exists() {
        error!("Failed to create .upserve directory in your config folder...");
        return;
    }

    let config: ClientConfig = match config::load_config(home.join(".config").join("upserve.toml"))
    {
        Ok(config) => config,
        Err(err) => {
            error!("Failed to load config from disk!");
            error!("{}", err);
            return;
        }
    };

    let client_state = Arc::new(State::new(config));

    setup_shutdown(client_state.clone());

    info!(
        "Attempting to connect to remote server... ({}:{})",
        client_state.config.master.ip(),
        client_state.config.master.port()
    );

    let stream =
        match TcpStream::connect_timeout(&client_state.config.master, Duration::from_secs(15)) {
            Ok(stream) => stream,
            Err(err) => {
                error!("Error connecting to master server: {}", err);
                return;
            }
        };

    info!(
        "Connected to remote server ({}:{})",
        client_state.config.master.ip(),
        client_state.config.master.port()
    );

    if stream
        .set_read_timeout(Some(Duration::from_secs(15)))
        .is_err()
    {
        error!("Failed to set stream read timeout");
    }

    if stream
        .set_write_timeout(Some(Duration::from_secs(15)))
        .is_err()
    {
        error!("Failed to set stream write timeout");
    }

    if stream.set_nodelay(true).is_err() {
        warn!("Failed to set Nagle's algorithm to false; larger uploads may fail!");
    }

    let mut connection = Connection::new(stream);

    if let Some(command) = args.command {
        match command {
            Commands::Upload(upload) => {
                if let Err(err) = upload.handle(&mut connection, &client_state) {
                    error!("Failed to upload file ({})", err);
                }
            }
            Commands::Delete(delete) => {
                if let Err(err) = delete.handle(&mut connection, &client_state) {
                    error!("Failed to delete file ({})", err);
                }
            }
            Commands::List(list) => {
                if let Err(err) = list.handle(&mut connection, &client_state) {
                    error!("Failed to retrieve list from remote server ({})", err);
                }
            }
        }
    }
}

pub fn setup_shutdown(state: Arc<State<ClientConfig>>) {
    ctrlc::set_handler(move || {
        state.running.store(false, Ordering::SeqCst);
        info!("Shutting down gracefully...");
    })
    .expect("Error setting Ctrl-C handler");
}
