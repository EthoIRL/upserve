use io::Error;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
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

pub fn start_client_listener(server_state: Arc<State<ServerConfig>>, server_database: Arc<RwLock<UpserveDatabase>>) -> Result<(), ServerStartError> {
    let listener = TcpListener::bind(server_state.config.master)?;
    listener.set_nonblocking(true)?;

    info!("Ready & waiting for client connections! ({}:{})", server_state.config.master.ip(), server_state.config.master.port());

    loop {
        if !server_state.running.load(Ordering::Relaxed) {
            return Ok(());
        }

        match listener.accept() {
            Ok((stream, _)) => {
                match stream.peer_addr() {
                    Ok(addr) => {
                        info!("[{}:{}] New incoming client connection!", addr.ip(), addr.port());
                    }
                    Err(err) => {
                        warn!("Failed to get inbound connection ip address! ({})", err);
                        continue;
                    }
                }

                let server_database_clone = server_database.clone();
                let server_state = server_state.clone();
                thread::spawn(move || {
                    let mut packet_sequence: u64 = 0;
                    server_state.generic_connection(stream, |stream, id, data| {
                        handle_client_packet(stream, id, data, &server_state, &server_database_clone, &mut packet_sequence);
                        true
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

pub fn start_web_listener(server_state: Arc<State<ServerConfig>>, server_database: Arc<RwLock<UpserveDatabase>>) -> Result<(), ServerStartError> {
    let listener = TcpListener::bind(server_state.config.web)?;

    info!("Web interface ready & waiting for connections! (http://{}:{}/)", server_state.config.web.ip(), server_state.config.web.port());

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

    #[error("Couldn't find requested media")]
    NotFound,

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

    let mut media_id = arguments[1].split_at(1).1
        .to_string();


    let is_raw = media_id.contains("&raw");
    let split_media_id: Vec<&str> = media_id.split("&raw").collect::<Vec<_>>();

    if split_media_id.is_empty() {
        return Err(MediaQueryError::Invalid);
    }

    if split_media_id.len() <= 1 && is_raw {
        return Err(MediaQueryError::Invalid);
    }

    media_id = match split_media_id.first() {
        Some(id) => id.to_string(),
        None => return Err(MediaQueryError::Invalid)
    };

    if !media_id.chars().all(|char| ALLOWED_CHARACTERS.contains(char)) {
        return Err(MediaQueryError::Invalid);
    }

    let database = server_database.write()
        .map_err(|_| MediaQueryError::Database)?;

    info!("Connection requested media_id: ({})", media_id);

    let request_content = database.content.get(&media_id)
        .ok_or(MediaQueryError::NotFound)?;

    let request_data = database.data.get(&media_id)
        .ok_or(MediaQueryError::NotFound)?;

    let file_name = format!("{}.{}", request_content.meta_data.name, request_content.meta_data.ext);

    let (og_type, og_tag, og_mime, html_tag) = match request_content.meta_data.mime_type.as_str() {
        m if m.starts_with("video/") => (
            "video.other",
            format!(r#"<meta property="og:video" content="{}/{}&raw">"#, server_state.config.open_graph_url, media_id),
            format!(r#"<meta property="og:video:type" content="{}">"#, m),
            format!(r#"<video controls src="/{}&raw"></video>"#, media_id)
        ),
        m if m.starts_with("image/") => (
            "website",
            format!(r#"<meta property="og:image" content="{}/{}&raw">"#, server_state.config.open_graph_url, media_id),
            format!(r#"<meta property="og:image:type" content="{}">"#, m),
            format!(r#"<img src="/{}&raw">"#, media_id)
        ),
        m if m.starts_with("audio/") => (
            "website",
            format!(r#"<meta property="og:audio" content="{}/{}&raw">"#, server_state.config.open_graph_url, media_id),
            format!(r#"<meta property="og:audio:type" content="{}">"#, m),
            format!(r#"<audio controls src="/{}&raw"></audio>"#, media_id)
        ),
        _ => {
            write_raw_data(&mut stream, &request_content.meta_data.mime_type, &file_name, request_data)?;
            return Ok(());
        },
    };

    if is_raw {
        write_raw_data(&mut stream, &request_content.meta_data.mime_type, &file_name, request_data)?;
        return Ok(());
    }

    let html = format!(
        r#"<!doctype html>
            <html>
            <head>
              <meta charset="utf-8">
              <meta property="og:type" content="{og_type}">
              <meta property="og:url" content="127.0.0.1/{mid}">
              {og_tag}
              {og_mime}
              <title>{name}</title>
            </head>
            <body>
              {html_tag}
            </body>
            </html>
        "#,
        mid = media_id,
        name = request_content.meta_data.name,
    );

    write!(
        stream,
        "HTTP/1.1 200 OK\r\n\
         Content-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n\
         {}",
        html.len(),
        html
    )?;
    stream.flush()?;

    Ok(())
}

fn write_raw_data(stream: &mut TcpStream, mime_type: &String, file_name: &String, request_data: &Vec<Vec<u8>>) -> io::Result<()> {
    write!(stream,
           "HTTP/1.1 200 OK\r\n\
           Content-Type: {}\r\n\
           Transfer-Encoding: chunked\r\n\
           Content-Disposition: attachment; filename=\"{}\"\r\n\
           Connection: close\r\n\r\n",
           mime_type, file_name)?;

    for chunk in request_data {
        write_chunk(stream, &chunk)?;
    }

    write_end_sequence(stream)?;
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