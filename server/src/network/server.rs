use io::Error;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{IpAddr, Shutdown, TcpListener, TcpStream};
use std::sync::{Arc, RwLock};
use std::sync::atomic::Ordering;
use std::{io, thread};
use std::time::Duration;
use thiserror::Error;
use tracing::{error, info, warn};
use proto::ALLOWED_CHARACTERS;
use proto::data::config::ServerConfig;
use proto::data::state::{State};
use crate::data::database::UpserveDatabase;
use crate::network::packets::client::handle_client_packet;

#[derive(Error, Debug)]
pub enum ServerStartError {
    #[error("Failed to bind to a local address! ({0})")]
    BindError(#[from] Error),
    #[error("Unknown error occurred while starting the server")]
    Unknown,
}

pub fn start_client_listener(ip: IpAddr, port: u16, server_state: Arc<State<ServerConfig>>, server_database: Arc<RwLock<UpserveDatabase>>) -> Result<(), ServerStartError> {
    let listener = TcpListener::bind((ip, port))?;
    listener.set_nonblocking(true)?;

    info!("Running internal listener on {}:{}", ip, port);

    loop {
        if !server_state.running.load(Ordering::Relaxed) {
            return Ok(());
        }

        match listener.accept() {
            Ok((stream, _)) => {
                let server_database_clone = server_database.clone();
                let server_state = server_state.clone();
                thread::spawn(move || {
                    server_state.generic_connection(stream, |stream, id, data| {
                        handle_client_packet(stream, id, data, &server_state, &server_database_clone);
                    });
                });
            },
            Err(err) => {
                if err.kind() == ErrorKind::WouldBlock {
                    thread::sleep(Duration::from_millis(10));
                    continue;
                }

                warn!("Error accepting connection ({})", err);
            }
        }
    }
}

pub fn start_web_listener(ip: IpAddr, port: u16, server_state: Arc<State<ServerConfig>>, server_database: Arc<RwLock<UpserveDatabase>>) -> Result<(), ServerStartError> {
    let listener = TcpListener::bind((ip, port))?;

    info!("Running web listener on {}:{}", ip, port);

    loop {
        if !server_state.running.load(Ordering::Relaxed) {
            return Ok(());
        }

        match listener.accept() {
            Ok((mut stream, _)) => {
                let server_database_clone = server_database.clone();
                let server_state = server_state.clone();
                thread::spawn(move || {
                    let Ok(stream_copy) = stream.try_clone() else {
                        error!("failed to acquire stream copy");
                        return;
                    };

                    match handle_web_connection(stream_copy, server_state, server_database_clone) {
                        Ok(_) => (),
                        Err(err) => {
                            error!("{}", err);
                            let close_response = "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

                            let _ = stream.write_all(close_response.as_bytes());
                            let _ = stream.flush();
                            let _ = stream.shutdown(Shutdown::Both);
                        }
                    }
                });
            },
            Err(err) => {
                if err.kind() == ErrorKind::WouldBlock {
                    thread::sleep(Duration::from_millis(10));
                    continue;
                }

                warn!("Error accepting connection ({})", err);
            }
        }
    }
}

#[derive(Error, Debug)]
pub enum MediaQueryError {
    #[error("Query format invalid")]
    Invalid,

    #[error("Failed to write lock and acquire the internal database")]
    Database,

    #[error("Failed to handle stream operation ({0})")]
    Network(#[from] Error),

    #[error("Unknown error occurred during user get query")]
    Unknown,
}

pub fn handle_web_connection(mut stream: TcpStream, server_state: Arc<State<ServerConfig>>, server_database: Arc<RwLock<UpserveDatabase>>) -> Result<(), MediaQueryError> {
    let mut reader = BufReader::new(&mut stream);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;

    let arguments: Vec<&str> = request_line
        .split_whitespace()
        .collect();

    if arguments.len() != 3 {
        return Err(MediaQueryError::Invalid);
    }

    if arguments[0] != "GET" {
        return Err(MediaQueryError::Invalid);
    }

    if arguments[1].len() > 8192 {
        return Err(MediaQueryError::Invalid);
    }

    if !arguments[1].starts_with("/") {
        return Err(MediaQueryError::Invalid);
    }

    let media_id = arguments[1].split_at(1).1
        .to_string();

    if !media_id.chars().all(|char| ALLOWED_CHARACTERS.contains(char)) {
        return Err(MediaQueryError::Invalid);
    }

    let database = server_database.write()
        .map_err(|_| MediaQueryError::Database)?;

    if !database.meta_data.contains_key(&media_id) {
        return Err(MediaQueryError::Invalid);
    }

    info!("Connection requested media_id: ({})", media_id);

    let request_metadata = database.meta_data.get(&media_id)
        .ok_or(MediaQueryError::Database)?;

    let request_data = database.data.get(&media_id)
        .ok_or(MediaQueryError::Database)?;

    let file_name = format!("{}.{}", request_metadata.name, request_metadata.ext);

    write!(stream,
           "HTTP/1.1 200 OK\r\n\
           Content-Type: {}\r\n\
           Transfer-Encoding: chunked\r\n\
           Content-Disposition: attachment; filename=\"{}\"\r\n\
           Connection: close\r\n\r\n",
           request_metadata.mime_type, file_name)?;

    for chunk in request_data {
        write_chunk(&mut stream, &chunk)?;
    }

    write_end_sequence(&mut stream)?;
    stream.flush()?;

    Ok(())
}

fn write_chunk(stream: &mut TcpStream, data: &[u8]) -> io::Result<()> {
    write!(stream, "{:X}\r\n", data.len())?;

    stream.write_all(data)?;
    stream.write_all(b"\r\n")?;

    Ok(())
}

fn write_end_sequence(stream: &mut TcpStream) -> io::Result<()> {
    stream.write_all(b"0\r\n\r\n")?;

    Ok(())
}