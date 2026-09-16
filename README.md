# UpServe
A lightweight CLI-based file hosting service written in Rust. Supports a super-bare bones HTTP server with full OpenGraph support (Discord + More), fully encrypted and self contained. A semi-alternative to [Open-MediaServer](https://github.com/StrateimTech/Open-MediaServer).

# Table of contents
- [Features](#features)
- [Limitations](#limitations-current)
- [Quickstart](#quickstart)
- [Configuration](#config)
- [Logging](#logging)
- [Trust](#trust)
- [Contributing](#contributing)
- [License](#license)

# Features
- File upload, listing, and deletion
- Lightweight HTTP server for file access and serving
- OpenGraph metadata support for shared links (Discord)
- AES-256-GCM encrypted CLI communications with protocol hardening
- Self-contained binaries (Server + Client) (<4MB Combined)
- Lightweight cli-based [Open-MediaServer](https://github.com/StrateimTech/Open-MediaServer) alternative 
- Uploads fully unlisted until shared (Privacy first) 
- Multithreaded uploading for maximum transfer rate
- Upload fault detection & auto-zipping directories
- Bare bones!

# Limitations (Current.)
- [ ] User accounts

# Quickstart
UpServe uses a client-server model, most of the heaving lifting is done server side with minimal impact for the client.

## Pre-built [Binaries](https://github.com/EthoIRL/upserve/releases/latest)
## Building from source

```
cargo build --release
```
You will find the binaries inside:

**Server**: ``./target/release/server``<br>
**Client**: ``./target/release/client``

Once you have your binaries run the server & client at least once and it'll autogenerate a default configuration file!<br> The applications can be safely shutdown now with ``CRTL+C``.

The default configurations can be found and accessed at ``APPDATA or XDG base/.config/upserve.toml`` for the client and ``~/config.toml`` for the server.

```
# Start server
./server
```

Running the client is simple as
```
./client [upload|delete|list] [optional: --help]
```

### Client Commands
- ``list``: Connects to the remote server and requests all known uploads and returns in a cute graph
  - ``./client list``
- ``upload``: Uploads a [directory/files/file] to the remote server returning a response once done. 
  - ``./client upload ./recordings``
    - recording-1.mp4
    - rust-2.mpv
    - rust-2-transcript.csv
  - ``./client upload ./verify.py``
    - verify.py
  - ``./client upload ./multipart-1.rs ./multipart-2.rs``
    - multipart-1.rs
    - multipart-2.rs
- ``delete``: Deletes an upload from the remote server
  - ``./client delete [ID]``

### Server Commands
The server has no commands and is fully configured via the toml file

# Config

### Client
``~/.config/upserve.toml`:

```toml
master = "0.0.0.0:6242"
shared_secret = "upserve-default-password-change!"
domains = ["https://example.com"]
connections = 4
queue = 128
```

- [master] The remote server's connection route, used when any command is performed
- [shared_secret] Symmetric key used for encryption, both sides must use the same key (Acts as derived auth)
- [domains] Displays Domain + ID when retrieving a list of all uploads (e.g. https://example.com/ID_HERE)
- [connections] Number of symmetric connections to the remote server (multithreaded uploading)
- [queue] Number of outbound packets at a singular time (Higher queue = Higher **potential** memory usage)

### Server

```toml
shared_secret = "upserve-default-password-change!"
master = "127.0.0.1:6242"
web = "0.0.0.0:8082"
open_graph_url = "0.0.0.0:8082"
database_location = "./db"

[upload]
max_file_mb = 750
max_timeout = "5m"
time_per_mb = "300ms"

[upload.id]
length = 4
type = "ascii"
set = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ-._~!$&'()*+,;=:@%"
```

- [shared_secret] Symmetric key used for encryption, both sides must use the same key (Acts as derived auth)
- [master] The server's requested ip/port for cli/uploading/list/delete
- [web] The server's requested ip/port for accessing the web ui 
- [database_location] Location of the database directory
- [max_file_mb] Maximum singular file size allowed in mb [Use: ```None``` for unlimited]
- [max_timeout] Maximum allowed timeout for incoming chucked uploads
- [time_per_mb] Timeout increase per mb for incoming chunked uploads
- [length] length for random generated ids 
- [set] Characters allowed in id generation

# Logging

``server`` and ``client`` both use [tracing](https://crates.io/crates/tracing), so logging levels such as ``info``, ``warn``, ``error``, are available.
```
RUST_LOG=error ./client
```

# Trust

The client and server operate in semi-mutual trust with each other. Do not treat the CLI interface as a public service, it is intended for somewhat trusted individuals.

# Contributing
Pull request and issue contributions are very welcome. Please feel free to suggest changes in PRs/Issues :)

# License
This project is licensed under either [MIT](LICENSE) or [Apache-2.0](LICENSE-APACHE), you choose.