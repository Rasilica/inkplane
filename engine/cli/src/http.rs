//! The few parts of HTTP a window on this computer needs. Only this computer can connect, and
//! only with the key in the address.

use crate::{
    files::Result,
    hub::{Hub, random},
};
use inkplane_engine::sync::wire::MOST_BYTES;
use serde_json::json;
use std::{
    collections::HashMap,
    io::{self, BufWriter, ErrorKind, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError, mpsc::TryRecvError},
    thread,
    time::Duration,
};
use tungstenite::{
    Error, Message, WebSocket,
    handshake::derive_accept_key,
    protocol::{CloseFrame, Role, WebSocketConfig, frame::coding::CloseCode},
};

const MOST_HEAD: usize = 16 << 10;
/// How long a connection waits for input before it looks for messages to send.
const TURN: Duration = Duration::from_millis(8);
const PATIENCE: Duration = Duration::from_secs(20);
/// Codes from 4000 on tell the window not to come back.
const OTHER_DOCUMENT: u16 = 4000;
const HOLE: &str = "<!--HOSTED-->";

/// Serves the window of whatever document is open.
pub struct Windows {
    shown: Arc<Shown>,
}

struct Shown {
    key: String,
    port: u16,
    /// The HTML file of the editor.
    page: PathBuf,
    hub: Mutex<Option<(String, Arc<Hub>)>>,
}

struct Request {
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
}

impl Windows {
    pub fn open(page: PathBuf, port: u16) -> Result<Self> {
        let html = std::fs::read(&page).map_err(|e| format!("the window {}: {e}", page.display()))?;
        if !html.windows(HOLE.len()).any(|w| w == HOLE.as_bytes()) {
            return Err(format!("{} is not a window of this version", page.display()));
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(|e| format!("port {port}: {e}"))?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let key = format!("{:016x}{:016x}", random()?, random()?);
        let shown = Arc::new(Shown { key, port, page, hub: Mutex::default() });
        let serving = shown.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let shown = serving.clone();
                // A connection that breaks concerns nobody else.
                thread::spawn(move || drop(shown.answer(stream)));
            }
        });
        Ok(Self { shown })
    }

    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}/?key={}", self.shown.port, self.shown.key)
    }

    /// Show another document. Windows of the one before say so.
    pub fn show(&self, hub: Option<Arc<Hub>>) -> Result<()> {
        let named = hub.map(|hub| Ok::<_, String>((format!("{:016x}", random()?), hub))).transpose()?;
        *self.shown.hub.lock().unwrap_or_else(PoisonError::into_inner) = named;
        Ok(())
    }
}

impl Shown {
    fn answer(&self, mut stream: TcpStream) -> io::Result<()> {
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        let Some(request) = read_head(&mut stream)? else { return refuse(&mut stream, "400 Bad Request") };
        // A page of another site must not reach this one under a name of its own.
        let hosts = [format!("127.0.0.1:{}", self.port), format!("localhost:{}", self.port)];
        let header = |name: &str| request.headers.get(name).map(String::as_str);
        let is_own = header("host").is_some_and(|host| hosts.iter().any(|h| h == host));
        let is_from_here = header("origin").is_none_or(|origin| hosts.iter().any(|h| origin == format!("http://{h}")));
        if !is_own || !is_from_here || request.query.get("key") != Some(&self.key) {
            return refuse(&mut stream, "403 Forbidden");
        }
        let hub = self.hub.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let Some((room, hub)) = hub else { return refuse(&mut stream, "404 Not Found") };
        match request.path.as_str() {
            "/" => self.send_page(&mut stream, &room, &hub),
            "/file" if request.query.get("room") == Some(&room) => send_file(stream, &hub),
            "/live" => {
                let Some(key) = header("sec-websocket-key") else { return refuse(&mut stream, "426 Upgrade Required") };
                let accept = derive_accept_key(key.as_bytes());
                write!(stream, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n")?;
                let name = request.query.get("name").filter(|n| !n.is_empty()).map_or("Window", String::as_str);
                let disk = hub.saves && request.query.get("disk").is_some_and(|v| v == "1");
                self.talk(stream, &hub, request.query.get("room") == Some(&room), name, &room, disk)
            }
            _ => refuse(&mut stream, "404 Not Found"),
        }
    }

    fn send_page(&self, stream: &mut TcpStream, room: &str, hub: &Hub) -> io::Result<()> {
        let html = std::fs::read_to_string(&self.page)?;
        let key = &self.key;
        let hosted = json!({"socket": format!("/live?key={key}&room={room}"), "file": format!("/file?key={key}&room={room}"), "room": room, "name": hub.name, "saves": hub.saves, "disk": hub.saves});
        let hosted = hosted.to_string().replace('<', "\\u003c");
        let html = html.replacen(HOLE, &format!("<script type=\"application/json\" id=\"hosted\">{hosted}</script>"), 1);
        head(stream, "200 OK", "text/html; charset=utf-8", &format!("Content-Length: {}\r\n", html.len()))?;
        stream.write_all(html.as_bytes())
    }

    fn talk(&self, stream: TcpStream, hub: &Hub, is_open: bool, name: &str, room: &str, disk: bool) -> io::Result<()> {
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(TURN))?;
        let limits = WebSocketConfig::default().max_message_size(Some(MOST_BYTES + MOST_HEAD)).max_frame_size(Some(MOST_BYTES + MOST_HEAD));
        let mut socket = WebSocket::from_raw_socket(stream, Role::Server, Some(limits));
        if !is_open {
            return end(&mut socket, OTHER_DOCUMENT, "another document was opened; load this page again");
        }
        let name: String = name.chars().take(60).collect();
        let (connection, inbox) = hub.enter(&name);
        let mut told = None;
        let reason = loop {
            if disk {
                let written = *hub.disk.lock().unwrap_or_else(PoisonError::into_inner);
                if told != Some(written) {
                    let note = written.map_or_else(|| "disk:failed".to_owned(), |seq| format!("disk:{seq}"));
                    if socket.send(Message::Text(note.into())).is_err() {
                        break None;
                    }
                    told = Some(written);
                }
            }
            match inbox.try_recv() {
                Ok(bytes) => {
                    if socket.send(Message::Binary(bytes.to_vec().into())).is_err() {
                        break None;
                    }
                    continue;
                }
                Err(TryRecvError::Disconnected) => break None,
                Err(TryRecvError::Empty) => {}
            }
            match socket.read() {
                Ok(Message::Binary(bytes)) => {
                    if let Err(error) = hub.receive(connection, &bytes) {
                        break Some((u16::from(CloseCode::Error), error));
                    }
                }
                Ok(_) => {}
                Err(Error::Io(error)) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    let is_shown = self.hub.lock().unwrap_or_else(PoisonError::into_inner).as_ref().is_some_and(|(now, _)| now == room);
                    if !is_shown {
                        break Some((OTHER_DOCUMENT, "another document was opened; load this page again".into()));
                    }
                }
                Err(_) => break None,
            }
        };
        hub.leave(connection);
        match reason {
            Some((code, reason)) => end(&mut socket, code, &reason),
            None => Ok(()),
        }
    }
}

fn end(socket: &mut WebSocket<TcpStream>, code: u16, reason: &str) -> io::Result<()> {
    // A close frame holds at most 123 bytes of text.
    let mut reason = reason.to_owned();
    reason.truncate(reason.floor_char_boundary(120));
    let _ = socket.close(Some(CloseFrame { code: code.into(), reason: reason.into() }));
    // Wait for the answer, so that the reason arrives before the connection ends.
    for _ in 0..50 {
        match socket.read() {
            Err(Error::Io(error)) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => break,
            Ok(_) => {}
        }
    }
    Ok(())
}

fn send_file(mut stream: TcpStream, hub: &Hub) -> io::Result<()> {
    // The number has to be known before the first byte, so nothing may change in between.
    let copy = hub.copy();
    head(&mut stream, "200 OK", "application/zip", &format!("X-Seq: {}\r\n", copy.seq))?;
    copy.save(None, BufWriter::new(stream)).and_then(|mut out| out.flush().map_err(|e| e.to_string())).map_err(io::Error::other)
}

fn head(stream: &mut TcpStream, status: &str, kind: &str, more: &str) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nCache-Control: no-store\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: frame-ancestors 'none'\r\n{more}\r\n"
    )
}

fn refuse(stream: &mut TcpStream, status: &str) -> io::Result<()> {
    head(stream, status, "text/plain", &format!("Content-Length: {}\r\n", status.len()))?;
    stream.write_all(status.as_bytes())
}

/// Read a GET request. `None` when it is none.
fn read_head(stream: &mut TcpStream) -> io::Result<Option<Request>> {
    let mut data = Vec::new();
    let mut part = [0; 2048];
    while !data.windows(4).any(|w| w == b"\r\n\r\n") {
        let count = stream.read(&mut part)?;
        if count == 0 || data.len() + count > MOST_HEAD {
            return Ok(None);
        }
        data.extend(&part[..count]);
    }
    Ok(parse(&data))
}

fn parse(data: &[u8]) -> Option<Request> {
    let mut lines = std::str::from_utf8(data).ok()?.split("\r\n");
    let target = lines.next()?.strip_prefix("GET ")?.split(' ').next()?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let query = query.split('&').filter_map(|pair| pair.split_once('=')).map(|(k, v)| (plain(k), plain(v))).collect();
    let headers = lines.filter_map(|line| line.split_once(':')).map(|(k, v)| (k.to_ascii_lowercase(), v.trim().to_owned())).collect();
    Some(Request { path: path.to_owned(), query, headers })
}

/// A part of a query without its escapes.
fn plain(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes.get(at + 1..at + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 2;
            }
            (b'+', _) => out.push(b' '),
            (byte, _) => out.push(byte),
        }
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
#[path = "tests_http.rs"]
mod tests;
