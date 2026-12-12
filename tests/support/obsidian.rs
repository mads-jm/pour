//! A stand-in for Obsidian's Local REST API: HTTPS on 127.0.0.1, at a port the
//! OS picks. `ApiClient` only speaks to `https://127.0.0.1:<port>` and accepts
//! any certificate, so the code under test runs unchanged.
//!
//! The private key beside this file is public on purpose and protects nothing.
//! See README.md here.

// Each test binary that includes this file uses a different part of it.
#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex};

use pour::transport::Transport;
use pour::transport::api::ApiClient;
use pour::transport::fs::FsWriter;
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};

/// Where the user's real Obsidian listens. Nothing here may go near it.
const REAL_OBSIDIAN_PORT: u16 = 27124;

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub method: String,
    /// As sent, percent-encoding and all.
    pub path: String,
    pub body: Vec<u8>,
}

/// What the stand-in does with a request it has read in full.
pub enum Reply {
    /// 200 with this body.
    Ok(Vec<u8>),
    /// This status, no body.
    Status(u16),
    /// 200 with this body, having stopped listening first.
    OkThenGone(Vec<u8>),
    /// Close the connection without answering.
    Drop,
    /// Keep the connection open without answering.
    Hang,
}

pub struct Obsidian {
    pub port: u16,
    requests: Arc<Mutex<Vec<Request>>>,
}

impl Obsidian {
    /// Answer every request with `reply`, except the `GET /` that
    /// `Transport::connect` probes with, which is always OK and not recorded.
    pub fn start(reply: impl Fn(&Request) -> Reply + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        assert_ne!(port, REAL_OBSIDIAN_PORT);

        let requests = Arc::new(Mutex::new(Vec::new()));
        let log = requests.clone();
        std::thread::spawn(move || serve(listener, reply, log));
        Self { port, requests }
    }

    /// A vault whose every note is `note`, and which accepts every write.
    pub fn serving(note: impl Into<Vec<u8>>) -> Self {
        let note = note.into();
        Self::start(move |request| match request.method.as_str() {
            "GET" => Reply::Ok(note.clone()),
            _ => Reply::Status(204),
        })
    }

    /// A vault kept on disk at `root`, as Obsidian keeps it: a GET reads the
    /// note there, or 404s, and a PUT writes it. A GET ending in `/` lists the
    /// folder, as [`listing`] does, and `/vault/` lists the root. A path after
    /// `/vault/` that starts with `/`, such as `/vault//`, is a 400, as Local
    /// REST API 5.6.0 refuses it as path traversal. `first` answers a request
    /// instead, when it returns `Some`.
    pub fn over(root: &Path, first: impl Fn(&Request) -> Option<Reply> + Send + 'static) -> Self {
        let root = root.to_path_buf();
        Self::start(move |request| {
            if let Some(reply) = first(request) {
                return reply;
            }
            let Some(path) = request.path.strip_prefix("/vault/") else {
                return Reply::Status(404);
            };
            let decoded = percent_decode(path);
            if decoded.starts_with('/') {
                return Reply::Status(400);
            }
            let file = root.join(decoded);
            match request.method.as_str() {
                "GET" if path.is_empty() || path.ends_with('/') => listing(&file),
                "GET" => std::fs::read(file).map_or(Reply::Status(404), Reply::Ok),
                "PUT" => match std::fs::write(file, &request.body) {
                    Ok(()) => Reply::Status(204),
                    Err(_) => Reply::Status(500),
                },
                _ => Reply::Status(405),
            }
        })
    }

    pub fn requests(&self) -> Vec<Request> {
        self.requests.lock().unwrap().clone()
    }

    /// The methods of the requests so far, in order.
    pub fn methods(&self) -> Vec<String> {
        self.requests().into_iter().map(|r| r.method).collect()
    }

    pub fn transport(&self, vault: &Path) -> Transport {
        transport_on(self.port, vault)
    }
}

/// A folder listing as the Local REST API gives one: `{"files": [...]}`, a
/// subfolder with a trailing `/`, hidden entries left out. A missing folder is
/// a 404, and so is one with no files under it at any depth, as the plugin
/// answers (CHANGELOG, #40).
pub fn listing(dir: &Path) -> Reply {
    fn has_files(dir: &Path) -> bool {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| {
                let path = e.path();
                if path.is_dir() {
                    has_files(&path)
                } else {
                    true
                }
            })
    }
    if !dir.is_dir() || !has_files(dir) {
        return Reply::Status(404);
    }
    let mut files: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                return None;
            }
            Some(if e.path().is_dir() {
                format!("{name}/")
            } else {
                name
            })
        })
        .collect();
    files.sort();
    Reply::Ok(
        serde_json::json!({ "files": files })
            .to_string()
            .into_bytes(),
    )
}

pub fn transport_on(port: u16, vault: &Path) -> Transport {
    assert_ne!(port, REAL_OBSIDIAN_PORT);
    Transport::Api(
        ApiClient::new(port, "test-key".to_string()).unwrap(),
        FsWriter::new(vault.to_path_buf()),
    )
}

/// A request path with its `%XX` escapes decoded.
pub fn percent_decode(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok());
        match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(byte) if bytes[i] == b'%' => {
                out.push(byte);
                i += 3;
            }
            _ => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap()
}

/// A port with nothing listening on it. Fixed, because one the OS has just
/// released could go to another test's stand-in.
pub const CLOSED_PORT: u16 = 1;

type Stream = StreamOwned<ServerConnection, TcpStream>;

fn serve(listener: TcpListener, reply: impl Fn(&Request) -> Reply, log: Arc<Mutex<Vec<Request>>>) {
    // Not a secret: test-only, see README.md.
    let cert = CertificateDer::from(include_bytes!("test-only-not-secret.cert.der").to_vec());
    let key = PrivatePkcs8KeyDer::from(include_bytes!("test-only-not-secret.key.der").to_vec());
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert], key.into())
        .unwrap();
    let config = Arc::new(config);

    let mut listener = Some(listener);
    let mut hung = Vec::new();
    while let Some(Ok((tcp, _))) = listener.as_ref().map(TcpListener::accept) {
        let tls = ServerConnection::new(config.clone()).unwrap();
        let mut stream = BufReader::new(StreamOwned::new(tls, tcp));
        let Some(request) = read_request(&mut stream) else {
            continue;
        };
        let mut stream = stream.into_inner();
        if request.path == "/" {
            respond(&mut stream, 200, b"");
            continue;
        }

        let answer = reply(&request);
        log.lock().unwrap().push(request);
        match answer {
            Reply::Ok(body) => respond(&mut stream, 200, &body),
            Reply::Status(status) => respond(&mut stream, status, b""),
            Reply::OkThenGone(body) => {
                listener = None;
                respond(&mut stream, 200, &body);
            }
            Reply::Drop => {}
            Reply::Hang => hung.push(stream),
        }
    }
}

fn read_request(stream: &mut BufReader<Stream>) -> Option<Request> {
    let mut line = String::new();
    stream.read_line(&mut line).ok()?;
    let mut words = line.split_whitespace();
    let (method, path) = (words.next()?.to_string(), words.next()?.to_string());

    let mut length = 0;
    loop {
        let mut header = String::new();
        stream.read_line(&mut header).ok()?;
        if header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().ok()?;
        }
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body).ok()?;
    Some(Request { method, path, body })
}

fn respond(stream: &mut Stream, status: u16, body: &[u8]) {
    // One connection per request, so the client never reuses one.
    let length = match status {
        204 => String::new(),
        _ => format!("Content-Length: {}\r\n", body.len()),
    };
    let head = format!("HTTP/1.1 {status} X\r\n{length}Connection: close\r\n\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    stream.conn.send_close_notify();
    let _ = stream.flush();
}
