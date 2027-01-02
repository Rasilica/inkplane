use super::*;
use crate::{files, seat::Seat};
use inkplane_engine::{
    api::Session,
    fig,
    sync::{Event, Peer},
};
use serde_json::Value;
use tungstenite::client::client_with_config;

/// A window without a browser.
struct Window {
    socket: WebSocket<TcpStream>,
    session: Session,
    peer: Peer,
    address: String,
    file: String,
}

fn get(address: &str, path: &str, host: Option<&str>, more: &str) -> (String, Vec<u8>) {
    let mut stream = TcpStream::connect(address).unwrap();
    write!(stream, "GET {path} HTTP/1.1\r\nHost: {}\r\n{more}\r\n", host.unwrap_or(address)).unwrap();
    let mut data = Vec::new();
    stream.read_to_end(&mut data).unwrap();
    let cut = data.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    (String::from_utf8(data[..cut].to_vec()).unwrap(), data.split_off(cut + 4))
}

fn hosted(address: &str, key: &str) -> Value {
    let (head, body) = get(address, &format!("/?{key}"), None, "");
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    let html = String::from_utf8(body).unwrap();
    let json = html.split_once("id=\"hosted\">").unwrap().1.split_once("</script>").unwrap().0;
    serde_json::from_str(json).unwrap()
}

impl Window {
    fn open(address: &str, hosted: &Value) -> Self {
        let stream = TcpStream::connect(address).unwrap();
        stream.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
        let url = format!("ws://{address}{}&name=%EB%AF%BC+Kim", hosted["socket"].as_str().unwrap());
        let (socket, _) = client_with_config(url, stream, None).unwrap();
        let mut session = Session::blank(files::fonts());
        let peer = Peer::new(&mut session.ed, 77, 0, 0);
        let mut window = Self { socket, session, peer, address: address.into(), file: hosted["file"].as_str().unwrap().into() };
        let hello = window.peer.hello();
        window.send(hello);
        window.rest();
        window
    }

    fn send(&mut self, bytes: Vec<u8>) {
        self.socket.send(Message::Binary(bytes.into())).unwrap();
    }

    /// Exchange messages until nothing comes for a while.
    fn rest(&mut self) {
        if let Some(batch) = self.peer.collect(&mut self.session.ed).unwrap() {
            self.send(batch);
        }
        while let Ok(Message::Binary(bytes)) = self.socket.read() {
            let mut out = Vec::new();
            for event in self.peer.receive(&mut self.session.ed, &bytes, &mut out).unwrap() {
                if event == Event::Reload {
                    let (head, body) = get(&self.address, &self.file, None, "");
                    let seq = head.lines().find_map(|l| l.strip_prefix("X-Seq: ")).unwrap().parse().unwrap();
                    self.peer.reload(&mut self.session.ed, fig::open(Arc::new(body)).unwrap(), seq, &mut out).unwrap();
                }
            }
            out.into_iter().for_each(|message| self.send(message));
        }
        self.session.settle();
    }

    fn call(&mut self, name: &str, args: Value) -> Value {
        self.session.call(name, &args).unwrap()
    }
}

/// The page is only a hole here; the real one is far larger.
fn page() -> PathBuf {
    let path = std::env::temp_dir().join(format!("inkplane-window-{}-{:?}.html", std::process::id(), thread::current().id()));
    std::fs::write(&path, format!("<!doctype html>{HOLE}")).unwrap();
    path
}

#[test]
fn a_person_and_a_model_edit_the_same_document() {
    let mut session = Session::blank(files::fonts());
    let id = session.call("create_node", &json!({"type": "RECTANGLE", "name": "Box", "width": 100, "height": 50})).unwrap()["id"].clone();
    let mut seat = Seat::new(&mut session, "Plan <1>".into()).unwrap();
    let windows = Windows::open(page(), 0).unwrap();
    windows.show(Some(seat.hub())).unwrap();
    let address = windows.address();
    let (address, key) = address.strip_prefix("http://").unwrap().split_once("/?").unwrap();
    let hosted = hosted(address, key);
    assert_eq!((&hosted["name"], &hosted["saves"]), (&json!("Plan <1>"), &json!(false)));

    let mut window = Window::open(address, &hosted);
    seat.sync(&mut session).unwrap();
    window.call("update_node", json!({"id": id, "set": {"x": 30}}));
    window.rest();
    session.call("update_node", &json!({"id": id, "set": {"fills": "#FF0000"}})).unwrap();
    seat.sync(&mut session).unwrap();
    window.rest();
    for s in [&mut session, &mut window.session] {
        let node = s.call("get_node", &json!({"id": id})).unwrap();
        assert_eq!((&node["x"], node["fills"].to_string().contains("FF0000")), (&json!(30), true), "{node}");
    }
    let model = window.peer.people().next().unwrap().1.clone();
    assert!(model.name == "AI" && model.state.contains(id.as_str().unwrap()), "{model:?}");

    // The model can ask what the person means by "this".
    let here = window.peer.here(&json!({"page": "0:1", "selection": [id, "9:9"]}).to_string()).unwrap();
    window.send(here);
    window.rest();
    seat.sync(&mut session).unwrap();
    assert_eq!(seat.follow(&mut session).as_deref(), Some("민 Kim"));
    assert_eq!(session.selection.len(), 1);

    // Another document: the window is told not to come back.
    windows.show(None).unwrap();
    let last = loop {
        match window.socket.read() {
            Ok(Message::Close(frame)) => break frame.unwrap(),
            Ok(_) | Err(Error::Io(_)) => {}
            Err(error) => panic!("{error}"),
        }
    };
    assert_eq!(u16::from(last.code), OTHER_DOCUMENT);
}

#[test]
fn only_the_address_with_its_key_opens_the_window() {
    let session = Session::blank(files::fonts());
    let hub = Hub::new(&session.ed.doc, session.ed.origin.clone(), "Plan".into(), true).unwrap();
    let windows = Windows::open(page(), 0).unwrap();
    windows.show(Some(hub)).unwrap();
    let address = windows.address();
    let (address, key) = address.strip_prefix("http://").unwrap().split_once("/?").unwrap();
    let status = |path: &str, host: Option<&str>, more: &str| get(address, path, host, more).0.split(' ').nth(1).unwrap().to_owned();
    let good = format!("/?{key}");
    assert_eq!(status(&good, None, ""), "200");
    assert_eq!(status("/", None, ""), "403");
    assert_eq!(status("/?key=0", None, ""), "403");
    assert_eq!(status(&good, Some("evil.example"), ""), "403", "a name that leads here");
    assert_eq!(status(&good, None, "Origin: http://evil.example\r\n"), "403", "a page of another site");
    assert_eq!(status(&format!("/file?{key}"), None, ""), "404", "the file of another document");
    assert_eq!(status(&format!("/other?{key}"), None, ""), "404");
}

#[test]
fn requests_are_read_with_care() {
    let read = |text: &str| parse(text.as_bytes());
    let request = read("GET /a?name=%EB%AF%BC+K&x=%zz HTTP/1.1\r\nHost: Here\r\n\r\n").unwrap();
    assert_eq!((request.path.as_str(), request.query["name"].as_str(), request.query["x"].as_str()), ("/a", "민 K", "%zz"));
    assert_eq!(request.headers["host"], "Here");
    assert!(read("POST / HTTP/1.1\r\n\r\n").is_none());
    assert!(read("").is_none());
}
