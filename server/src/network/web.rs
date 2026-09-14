use crate::data::config::ServerConfig;
use crate::data::content::Content;
use crate::data::database::{FileError, UpserveDatabase};
use crate::network::error::TcpServerError;
use parking_lot::RwLock;
use proto::ALLOWED_CHARACTERS;
use proto::data::state::State;
use std::fs::File;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::{io, thread};
use thiserror::Error;
use tracing::{error, info, warn};

pub fn start_web_listener(
    server_state: Arc<State<ServerConfig>>,
    server_database: Arc<RwLock<UpserveDatabase>>,
) -> Result<(), TcpServerError> {
    let listener = TcpListener::bind(server_state.config.web)?;

    info!(
        "Web interface ready & waiting for connections! (http://{}:{}/)",
        server_state.config.web.ip(),
        server_state.config.web.port()
    );

    thread::spawn(move || {
        loop {
            if !server_state.running.load(Ordering::Relaxed) {
                return;
            }

            match listener.accept() {
                Ok((mut stream, _)) => {
                    let peer_address = match stream.peer_addr() {
                        Ok(addr) => addr,
                        Err(err) => {
                            warn!("Failed to get inbound connection ip address!");
                            error!("{}", err);
                            continue;
                        }
                    };

                    if let Err(err) = stream.set_read_timeout(Some(Duration::from_secs(5))) {
                        warn!(
                            "[{}:{}] Failed to set stream read timeout ({})",
                            peer_address.ip(),
                            peer_address.port(),
                            err
                        );
                        continue;
                    }

                    if let Err(err) = stream.set_write_timeout(Some(Duration::from_secs(5))) {
                        warn!(
                            "[{}:{}] Failed to set stream write timeout ({})",
                            peer_address.ip(),
                            peer_address.port(),
                            err
                        );
                        continue;
                    }

                    let server_database_clone = server_database.clone();
                    let server_state = server_state.clone();
                    thread::spawn(move || {
                        let Ok(stream_copy) = stream.try_clone() else {
                            error!(
                                "[{}:{}] Failed to acquire stream copy",
                                peer_address.ip(),
                                peer_address.port()
                            );
                            return;
                        };

                        if let Err(err) = handle_web_connection(
                            stream_copy,
                            peer_address,
                            server_state,
                            server_database_clone,
                        ) {
                            if let Ok(addr) = stream.peer_addr() {
                                error!("[{}:{}] {}", addr.ip(), addr.port(), err);
                            }

                            const CLOSE_RESPONSE: &[u8] =
                                "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                                    .as_bytes();

                            let _ = stream.write_all(CLOSE_RESPONSE);
                            let _ = stream.flush();
                            let _ = stream.shutdown(Shutdown::Both);
                        }
                    });
                }
                Err(err) => {
                    if err.kind() == ErrorKind::WouldBlock {
                        thread::sleep(Duration::from_millis(10));
                        continue;
                    }

                    warn!("Error accepting connection ({})", err);
                }
            }
        }
    });

    Ok(())
}

#[derive(Error, Debug)]
pub enum MediaQueryError {
    #[error("Parser: [{0}]")]
    Parsing(#[from] ParseError),

    #[error("Couldn't find requested media")]
    NotFound,

    #[error("Failed to handle stream operation ({0})")]
    Network(#[from] io::Error),

    #[error("Unknown error occurred during user get query")]
    Unknown,

    #[error("Failed acquire internal media data ({0})")]
    File(#[from] FileError),
}

#[derive(Error, Debug)]
pub enum ParseError {
    #[error("Incoming request is large; length > 8192")]
    Large(usize),

    #[error("Method is not recognized")]
    NoMethod,

    #[error("Path is not recognized")]
    NoPath,

    #[error("Method is not GET")]
    BadMethod,

    #[error("Path is not deliminated")]
    NoDeliminator,

    #[error("Bad or invalid id requested")]
    BadId,
}

struct MediaRequest<'a> {
    pub media_id: &'a str,
    pub raw: bool,
}

impl<'a> MediaRequest<'a> {
    fn parse(line: &'a str) -> Result<Self, ParseError> {
        const REQUEST_MAX_CHARS: usize = 64;

        if line.len() > REQUEST_MAX_CHARS {
            return Err(ParseError::Large(line.len()));
        }

        let mut request_parts = line.splitn(3, char::is_whitespace);

        let method = request_parts.next().ok_or(ParseError::NoMethod)?;
        let path = request_parts.next().ok_or(ParseError::NoPath)?;

        if method != "GET" {
            return Err(ParseError::BadMethod);
        }

        if !path.starts_with("/") {
            return Err(ParseError::NoDeliminator);
        }

        let (path, raw) = match path.strip_suffix("&raw") {
            Some(p) => (p, true),
            None => (path, false),
        };

        // While unbounded in matches the incoming length check should prevent abuse
        let media_id = path.trim_matches('/');
        if media_id.contains('/') {
            return Err(ParseError::BadId);
        }

        if media_id.is_empty() {
            return Err(ParseError::BadId);
        };

        if !media_id
            .chars()
            .all(|char| ALLOWED_CHARACTERS.contains(char))
        {
            return Err(ParseError::BadId);
        }

        Ok(Self { media_id, raw })
    }
}

pub fn handle_web_connection(
    mut stream: TcpStream,
    peer_address: SocketAddr,
    server_state: Arc<State<ServerConfig>>,
    server_database: Arc<RwLock<UpserveDatabase>>,
) -> Result<(), MediaQueryError> {
    const MAX_REQUEST_LENGTH: usize = 64;
    let request_reader = BufReader::new(&mut stream);

    let mut line = String::with_capacity(32);
    let length = request_reader
        .take(MAX_REQUEST_LENGTH as u64)
        .read_line(&mut line)?;

    if length == 0 {
        return Err(MediaQueryError::Unknown);
    }

    let request = MediaRequest::parse(&line)?;

    info!(
        "[{}:{}] Connection requested media (ID: {}, Raw: {})",
        peer_address.ip(),
        peer_address.port(),
        request.media_id,
        request.raw
    );

    let content = {
        let database = server_database.read();

        database
            .content
            .get_by_id(request.media_id)
            .ok_or(MediaQueryError::NotFound)?
            .clone()
    };

    let Some(content_mime) = &content.mime else {
        warn!(
            "[{}:{}] Content does not have mime computed!! Is it done uploading yet?",
            peer_address.ip(),
            peer_address.port()
        );
        return Err(MediaQueryError::Unknown);
    };

    let (og_type, og_tag, og_mime, html_tag) = match content_mime.as_str() {
        m if m.starts_with("video/") => (
            "video.other",
            format!(
                r#"<meta property="og:video" content="{}/{}&raw">"#,
                server_state.config.open_graph_url, request.media_id
            ),
            format!(r#"<meta property="og:video:type" content="{}">"#, m),
            format!(
                r#"<video controls src="/{}&raw" style="width:100%;height:100%"></video>"#,
                request.media_id
            ),
        ),
        m if m.starts_with("image/") => (
            "website",
            format!(
                r#"<meta property="og:image" content="{}/{}&raw">"#,
                server_state.config.open_graph_url, request.media_id
            ),
            format!(r#"<meta property="og:image:type" content="{}">"#, m),
            format!(r#"<img src="/{}&raw">"#, request.media_id),
        ),
        m if m.starts_with("audio/") => (
            "website",
            format!(
                r#"<meta property="og:audio" content="{}/{}&raw">"#,
                server_state.config.open_graph_url, request.media_id
            ),
            format!(r#"<meta property="og:audio:type" content="{}">"#, m),
            format!(
                r#"<audio controls src="/{}&raw"></audio>"#,
                request.media_id
            ),
        ),
        _ => {
            write_raw_content(
                &mut stream,
                peer_address,
                server_database,
                &request,
                &content,
                &content.name,
            )?;
            return Ok(());
        }
    };

    if request.raw {
        write_raw_content(
            &mut stream,
            peer_address,
            server_database,
            &request,
            &content,
            &content.name,
        )?;
        return Ok(());
    }

    let html = format!(
        r#"<!doctype html>
            <html style="width:100%;height:100%;">
            <head>
              <meta charset="utf-8">
              <meta property="og:title" content="{name} - qp"/>
              <meta property="og:url" content="{open_graph_url}/{mid}">
              <meta property="og:type" content="{og_type}">
              {og_tag}
              {og_mime}
              <meta name="twitter:card" content="summary_large_image">
              <meta name="twitter:title" content="{name} - qp">
              <title>{name} - qp</title>
            </head>
            <body style="width:100%;height:100%;margin:0;">
              {html_tag}
            </body>
            </html>
        "#,
        mid = request.media_id,
        name = content.name,
        open_graph_url = server_state.config.open_graph_url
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

fn write_raw_content(
    stream: &mut TcpStream,
    peer_address: SocketAddr,
    server_database: Arc<RwLock<UpserveDatabase>>,
    request: &MediaRequest,
    content: &Content,
    file_name: &str,
) -> Result<(), MediaQueryError> {
    let file_path = { server_database.read().get_media_path(request.media_id)? };

    if !file_path.exists() {
        return Err(MediaQueryError::File(FileError::Missing));
    }

    let Some(mime_type) = &content.mime else {
        warn!(
            "[{}:{}] Content does not have mime computed!! Is it done uploading yet?",
            peer_address.ip(),
            peer_address.port()
        );
        return Err(MediaQueryError::Unknown);
    };

    write!(
        stream,
        "HTTP/1.1 200 OK\r\n\
           Content-Type: {}\r\n\
           Transfer-Encoding: chunked\r\n\
           Content-Disposition: attachment; filename=\"{}\"\r\n\
           Connection: close\r\n\r\n",
        &mime_type, file_name
    )?;

    let file = File::open(file_path)?;
    let mut reader = BufReader::with_capacity(proto::CHUNK_SIZE as usize, file);

    loop {
        let buffer = reader.fill_buf()?;
        let length = buffer.len();

        if length == 0 {
            break;
        }

        write_chunk(stream, buffer)?;

        reader.consume(length);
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
