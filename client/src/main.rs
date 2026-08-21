use std::env;
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use clap::Parser;
use tracing::{error, info, warn};
use tracing_subscriber::FmtSubscriber;
use proto::data::config;
use proto::data::config::ClientConfig;
use proto::data::state::{Connection, State};
use crate::cli::{ApplicationArguments, Commands};

mod cli;
mod remote;

fn main() {
    println!(r#"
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
     Version: 0.1.0                                         ##-##      ##- ##       
                                                             #.           ##        
"#);
    tracing::subscriber::set_global_default(FmtSubscriber::new())
        .expect("Failed to set default tracing subscriber.");

    let args = ApplicationArguments::parse();

    let home = match env::home_dir() {
        Some(home) => home,
        None => {
            error!("Couldn't find home directory, see https://doc.rust-lang.org/std/env/fn.home_dir.html");
            return;
        }
    };

    if !home.join(".config").exists() {
        error!("Failed to create .upserve directory in your config folder...");
        return;
    }

    let config: ClientConfig = match config::load_config(home.join(".config").join("upserve.toml")) {
        Ok(config) => config,
        Err(err) => {
            error!("Failed to load config from disk!");
            error!("{}", err);
            return;
        }
    };

    let secret = config.shared_secret.clone();
    let client_state = Arc::new(State::new(config, secret));

    setup_shutdown(client_state.clone());

    info!("Attempting to connect to remote server... ({}:{})", client_state.config.master.ip(), client_state.config.master.port());

    let stream = match TcpStream::connect(client_state.config.master) {
        Ok(stream) => stream,
        Err(err) => {
            error!("Error connecting to master server: {}", err);
            return;
        }
    };

    info!("Connected to remote server ({}:{})", client_state.config.master.ip(), client_state.config.master.port());

    if stream.set_read_timeout(Some(Duration::from_secs(15))).is_err() {
        error!("Failed to set stream read timeout");
    }

    if stream.set_write_timeout(Some(Duration::from_secs(15))).is_err() {
        error!("Failed to set stream write timeout");
    }

    if stream.set_nodelay(true).is_err() {
        warn!("Failed to set Nagle's algorithm to false; larger uploads may fail!");
    }

    let mut connection = Connection::new(stream);
    
    if let Some(command) = args.command {
        match command {
            Commands::Upload { paths } => {
                if let Err(err) = remote::handle_upload(&mut connection, &client_state, &paths) {
                    error!("Failed to upload file ({})", err);
                }
            },
            Commands::Delete { target } => {
                if let Err(err) = remote::handle_delete(&mut connection, &client_state, &target) {
                    error!("Failed to delete file ({})", err);
                }
            },
            Commands::List => {
                // if let Err(err) = remote::handle_list(&mut connection, &client_state) {
                //     error!("Failed to retrieve list from remote server ({})", err);
                // }
            }
        }
    }
}

pub fn setup_shutdown(state: Arc<State<ClientConfig>>) {
    ctrlc::set_handler(move || {
        state.running.store(false, Ordering::SeqCst);
        info!("Shutting down gracefully...");
    }).expect("Error setting Ctrl-C handler");
}