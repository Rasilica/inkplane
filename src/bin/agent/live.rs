// The listener lives only as long as the owning stdio process.
use super::Session;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    time::Duration,
};

pub(super) fn start(session: Arc<Mutex<Session>>, path: &str) -> io::Result<()> {
    let mut html = String::new();
    std::fs::File::open(path)?
        .take(2_000_001)
        .read_to_string(&mut html)?;
    if html.len() > 2_000_000 || !html.contains("<title>Inkplane</title>") {
        return Err(io::Error::other("expected built Inkplane.html"));
    }
    html.push_str(concat!(
        "<script>",
        include_str!("../../../web/live.js"),
        "</script>"
    ));
    let mut random = [0u8; 24];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
    let token = random
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect::<String>();
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let host = listener.local_addr()?.to_string();
    let root = format!("/{token}/");
    session.lock().unwrap().url = Some(format!("http://{host}{root}"));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            if let Err(e) = respond(stream, &host, &root, &html, &session)
                && !matches!(
                    e.kind(),
                    io::ErrorKind::BrokenPipe
                        | io::ErrorKind::ConnectionReset
                        | io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                )
            {
                eprintln!("preview connection failed: {:?}", e.kind())
            }
        }
    });
    Ok(())
}

fn respond(
    mut socket: TcpStream,
    host: &str,
    root: &str,
    html: &str,
    session: &Mutex<Session>,
) -> io::Result<()> {
    socket.set_read_timeout(Some(Duration::from_millis(750)))?;
    socket.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut lines = BufReader::new((&socket).take(8192)).lines();
    let Some(first) = lines.next().transpose()? else {
        return Ok(());
    };
    let mut valid = false;
    let mut complete = false;
    for line in lines {
        let line = line?;
        if line.is_empty() {
            complete = true;
            break;
        }
        if let Some((key, value)) = line.split_once(':') {
            if key.eq_ignore_ascii_case("host") {
                valid = value.trim() == host
            }
            if key.eq_ignore_ascii_case("origin") && value.trim() != format!("http://{host}") {
                return Ok(());
            }
        }
    }
    let path = first
        .strip_prefix("GET ")
        .and_then(|s| s.strip_suffix(" HTTP/1.1"))
        .and_then(|s| s.strip_prefix(root));
    let data;
    let (status, kind, body) = match path.filter(|_| valid && complete) {
        Some("") => ("200 OK", "text/html", html.as_bytes()),
        Some(p) if p.starts_with("state?after=") => {
            let state = session.lock().unwrap();
            let after = p
                .strip_prefix("state?after=")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            if after == state.revision || state.revision == 0 {
                ("204 No Content", "application/json", &[][..])
            } else {
                data = serde_json::to_vec(&(
                    state.revision,
                    state.project.current().document(),
                    (after < state.asset_revision).then_some(&state.assets),
                ))?;
                ("200 OK", "application/json", data.as_slice())
            }
        }
        _ => ("404 Not Found", "text/plain", &[][..]),
    };
    write!(
        socket,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\nX-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\nContent-Security-Policy: default-src 'none'; connect-src 'self'; script-src 'unsafe-inline' 'wasm-unsafe-eval'; style-src 'unsafe-inline'; img-src data: blob:; base-uri 'none'\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )?;
    socket.write_all(body)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use serde_json::json;
    fn get(host: &str, path: &str, header: &str) -> String {
        let mut s = TcpStream::connect(host).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        write!(s, "GET {path} HTTP/1.1\r\nHost: {header}\r\n\r\n").unwrap();
        let mut reply = String::new();
        s.read_to_string(&mut reply).unwrap();
        reply
    }
    #[test]
    fn private_preview_omits_unchanged_assets() {
        let session = Arc::new(Mutex::new(Session::default()));
        start(session.clone(), "web/index.html").unwrap();
        let url = session.lock().unwrap().url.clone().unwrap();
        let (host, root) = url
            .strip_prefix("http://")
            .unwrap()
            .split_once('/')
            .unwrap();
        assert!(get(host, "/", host).starts_with("HTTP/1.1 404"));
        assert!(get(host, &format!("/{root}"), "invalid").starts_with("HTTP/1.1 404"));
        assert!(get(host, &format!("/{root}"), host).contains("Cache-Control: no-store"));
        let fetch = |after| get(host, &format!("/{root}state?after={after}"), host);
        assert!(fetch(0).starts_with("HTTP/1.1 204"));
        let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
        let input = json!({"width":320,"height":200,"items":[{"id":"a","role":"image","src":png,"text":"test","height":60}]});
        let mut s = session.lock().unwrap();
        s.review(json!({"revision":0,"input":input})).unwrap();
        drop(s);
        assert!(fetch(0).contains(png));
        assert!(fetch(1).starts_with("HTTP/1.1 204"));
        session
            .lock()
            .unwrap()
            .edit(json!({"revision":1,"command":{"move":[[0],2,0]}}))
            .unwrap();
        let reply = fetch(1);
        assert!(reply.starts_with("HTTP/1.1 200") && !reply.contains(png));
        assert!(fetch(0).contains(png));
    }
}
