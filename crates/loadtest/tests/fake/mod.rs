//! A tiny stand-in for the application: sign-in with session and XSRF
//! cookies like Laravel, a few pages and one write. One request per
//! connection (`Connection: close`). Like the application it answers 406
//! when the `accept` header does not fit (JSON for the API, HTML for
//! pages), and below `/broken` it answers 400 to everything.

#![expect(clippy::expect_used, reason = "test helpers fail by panicking")]

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

/// The password the stand-in accepts: random per test process, so no
/// password is written in the code.
pub fn password() -> &'static str {
    static PASSWORD: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    PASSWORD.get_or_init(|| {
        use std::hash::{BuildHasher, RandomState};
        let state = RandomState::new();
        format!("{:016x}{:016x}", state.hash_one(1_u8), state.hash_one(2_u8))
    })
}

/// A password the stand-in refuses.
pub fn wrong_password() -> String {
    format!("{}-wrong", password())
}

#[derive(Debug, Default)]
pub struct Counters {
    pub writes: AtomicU64,
    pub sign_ins: AtomicU64,
    /// The `name` of every write, in order.
    pub names: Mutex<Vec<String>>,
}

pub struct Fake {
    pub url: String,
    pub counters: Arc<Counters>,
}

pub async fn start() -> Fake {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let address: SocketAddr = listener.local_addr().expect("address");
    let counters = Arc::new(Counters::default());
    let shared = Arc::clone(&counters);
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let counters = Arc::clone(&shared);
            tokio::spawn(async move {
                let _ = serve(stream, &counters).await;
            });
        }
    });
    Fake {
        url: format!("http://{address}"),
        counters,
    }
}

struct Request {
    method: String,
    path: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

impl Request {
    fn cookie(&self, name: &str) -> Option<&str> {
        self.headers.get("cookie")?.split("; ").find_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            (key == name).then_some(value)
        })
    }

    fn signed_in(&self) -> bool {
        self.cookie("sess").is_some_and(|value| value.starts_with("user-"))
    }

    fn xsrf_ok(&self) -> bool {
        self.headers.get("x-xsrf-token").is_some_and(|token| token == "tok=")
    }
}

async fn read(stream: &mut TcpStream) -> std::io::Result<Request> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).await?;
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_owned();
    let path = parts.next().unwrap_or_default().to_owned();
    let mut headers = BTreeMap::new();
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).await?;
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }
    let length: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut body = vec![0; length];
    reader.read_exact(&mut body).await?;
    Ok(Request {
        method,
        path,
        headers,
        body,
    })
}

async fn serve(mut stream: TcpStream, counters: &Counters) -> std::io::Result<()> {
    let request = read(&mut stream).await?;
    let (status, extra, body) = answer(&request, counters).await;
    let mut head = format!(
        "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n",
        body.len()
    );
    for header in extra {
        head.push_str(&header);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body.as_bytes()).await?;
    stream.shutdown().await
}

/// The answer before any route: 400 below `/broken`, 406 for a GET whose
/// `accept` does not fit the path.
fn refused(request: &Request) -> Option<u16> {
    if request.path.starts_with("/broken") {
        return Some(400);
    }
    let wants = if request.path.starts_with("/api/") {
        "application/json"
    } else {
        "text/html"
    };
    let accept = request.headers.get("accept").map_or("", String::as_str);
    (request.method == "GET" && !accept.starts_with(wants)).then_some(406)
}

/// The one write: counts it and keeps its `name`.
fn write(request: &Request, counters: &Counters) -> (u16, Vec<String>, String) {
    counters.writes.fetch_add(1, Ordering::Relaxed);
    let input: serde_json::Value = serde_json::from_slice(&request.body).unwrap_or_default();
    let name = input["name"].as_str().unwrap_or_default().to_owned();
    counters.names.lock().expect("names").push(name);
    (201, vec![], r#"{"id":1}"#.to_owned())
}

async fn answer(request: &Request, counters: &Counters) -> (u16, Vec<String>, String) {
    let login = vec!["location: /login".to_owned()];
    if let Some(status) = refused(request) {
        return (status, vec![], "{}".to_owned());
    }
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/login") => (
            200,
            vec![
                "set-cookie: XSRF-TOKEN=tok%3D; path=/; max-age=7200".to_owned(),
                "set-cookie: sess=guest; path=/; httponly".to_owned(),
            ],
            "<html>login</html>".to_owned(),
        ),
        ("POST", "/login") if !request.xsrf_ok() => (419, vec![], "{}".to_owned()),
        ("POST", "/login") => {
            let input: serde_json::Value = serde_json::from_slice(&request.body).unwrap_or_default();
            let email = input["email"].as_str().unwrap_or_default();
            if input["password"] == password() && email.ends_with("@example.test") {
                counters.sign_ins.fetch_add(1, Ordering::Relaxed);
                (
                    302,
                    vec![
                        "location: http://fake/".to_owned(),
                        format!("set-cookie: sess=user-{email}; path=/"),
                    ],
                    String::new(),
                )
            } else {
                (422, vec![], r#"{"errors":{"email":"failed"}}"#.to_owned())
            }
        }
        _ if !request.signed_in() => (302, login, String::new()),
        ("GET", "/") => (200, vec![], "<html>home</html>".to_owned()),
        ("GET", "/api/spaces") => (200, vec![], r#"[{"id":5,"name":"Raum"}]"#.to_owned()),
        ("GET", "/spaces/5") => (200, vec![], "<html>space</html>".to_owned()),
        ("POST", "/api/spaces/5/sections") if request.xsrf_ok() => write(request, counters),
        ("POST", _) => (419, vec![], "{}".to_owned()),
        ("GET", "/slow") => {
            tokio::time::sleep(Duration::from_millis(400)).await;
            (200, vec![], "late".to_owned())
        }
        _ => (404, vec![], "{}".to_owned()),
    }
}
