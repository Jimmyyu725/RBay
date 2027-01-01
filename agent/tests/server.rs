//! End-to-end checks against the real binary on loopback.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const TOKEN: &str = "test-only-token-0123456789";

struct Agent {
    child: Child,
    port: u16,
}

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rbay-agent"));
    for name in [
        "TOKEN",
        "PORT",
        "DOCKER",
        "SERVICES_FILE",
        "MANAGE",
        "WEB",
        "FILES_ROOT",
        "FILES_WRITE",
        "SITE",
    ] {
        command.env_remove(format!("RBAY_{name}"));
    }
    command
}

fn start() -> Agent {
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let child = command()
        .env("RBAY_TOKEN", TOKEN)
        .env("RBAY_PORT", port.to_string())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let agent = Agent { child, port };
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        // The port opens before warm-up ends; a full answer means it is ready.
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return agent;
        }
        assert!(Instant::now() < deadline, "agent did not start");
        sleep(Duration::from_millis(50));
    }
}

fn request(port: u16, method: &str, path: &str, headers: &str) -> (u16, String, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n{headers}\r\n"
    )
    .unwrap();
    let mut text = String::new();
    stream.read_to_string(&mut text).unwrap();
    let (head, body) = text.split_once("\r\n\r\n").unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, head.to_owned(), body.to_owned())
}

fn get(port: u16, path: &str) -> Value {
    let auth = format!("Authorization: Bearer {TOKEN}\r\n");
    let (status, _, body) = request(port, "GET", path, &auth);
    assert_eq!(status, 200, "{path}");
    serde_json::from_str(&body).unwrap()
}

fn keys(value: &Value) -> Vec<&str> {
    value.as_object().unwrap().keys().map(String::as_str).collect()
}

#[test]
fn refuses_to_start_without_a_strong_token() {
    assert_eq!(command().output().unwrap().status.code(), Some(2));
    let output = command().env("RBAY_TOKEN", "weak-secret").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let text = [output.stdout, output.stderr].concat();
    assert!(!String::from_utf8_lossy(&text).contains("weak-secret"));
}

#[test]
fn every_route_requires_the_token() {
    let agent = start();
    let bad = [
        String::new(),
        "Authorization: Bearer wrong-token-0123456789abc\r\n".into(),
        format!("Authorization: Basic {TOKEN}\r\n"),
        format!("Authorization: Bearer {TOKEN}x\r\n"),
        format!("Authorization: Bearer {TOKEN}\r\nAuthorization: Bearer {TOKEN}\r\n"),
    ];
    for path in [
        "/metrics/live",
        "/metrics/history?range=60",
        "/metrics/traffic",
        "/storage.json",
        "/api/services",
        "/missing",
        &format!("/metrics/live?token={TOKEN}"),
    ] {
        for headers in &bad {
            let (status, head, body) = request(agent.port, "GET", path, headers);
            assert_eq!(status, 401, "{path}");
            assert!(head.to_lowercase().contains("www-authenticate: bearer"));
            assert_eq!(body, r#"{"error":"unauthorized"}"#);
        }
    }
    let auth = format!("Authorization: Bearer {TOKEN}\r\n");
    assert_eq!(request(agent.port, "GET", "/missing", &auth).0, 404);
    assert_eq!(request(agent.port, "POST", "/metrics/live", &auth).0, 405);
    assert_eq!(request(agent.port, "GET", "/metrics/history?range=x", &auth).0, 400);
}

#[test]
fn serves_the_documented_protocol() {
    let mut agent = start();
    let port = agent.port;

    let live = get(port, "/metrics/live");
    let sample = &live["sample"];
    // serde_json sorts object keys.
    assert_eq!(
        keys(sample),
        ["arc", "cores", "cpu", "mem", "memTotal", "nvmeTemp", "rd", "rx", "t", "temp", "tx", "wr"]
    );
    assert_eq!(keys(&live["info"]), ["containers", "cores", "host", "kernel", "load", "uptime"]);
    assert_eq!(live["info"]["containers"], json!([]));
    assert_eq!(live["info"]["load"].as_array().unwrap().len(), 3);
    let cores = sample["cores"].as_array().unwrap();
    assert_eq!(live["info"]["cores"], json!(cores.len()));
    assert!(!cores.is_empty());
    let (mem, total) = (sample["mem"].as_u64().unwrap(), sample["memTotal"].as_u64().unwrap());
    assert!(mem > 0 && mem <= total);

    sleep(Duration::from_millis(4500));
    let later = get(port, "/metrics/live");
    let step = later["sample"]["t"].as_f64().unwrap() - sample["t"].as_f64().unwrap();
    assert!((1.5..=8.0).contains(&step), "sampling step {step}");

    let history = get(port, "/metrics/history?range=3600");
    assert_eq!(keys(&history), ["cpu", "mem", "memTotal", "rd", "rx", "t", "temp", "tx", "wr"]);
    let len = history["t"].as_array().unwrap().len();
    assert!(len >= 2);
    for column in ["cpu", "mem", "rx", "tx", "rd", "wr", "temp"] {
        assert_eq!(history[column].as_array().unwrap().len(), len, "{column}");
    }
    assert_eq!(history["memTotal"], json!(total));

    let storage = get(port, "/storage.json");
    assert_eq!(keys(&storage), ["checked", "items", "root", "total", "used"]);
    assert_eq!(keys(&storage["root"]), ["available", "total", "used"]);
    assert!(storage["total"].is_null() && storage["used"].is_null());

    let traffic = get(port, "/metrics/traffic");
    assert_eq!(keys(&traffic), ["day", "hour", "month", "services", "since"]);
    assert_eq!(keys(&traffic["hour"][0]), ["label", "lanRx", "lanTx", "rx", "tx"]);
    assert_eq!(get(port, "/api/services"), json!([]));

    // Nothing the agent logged may contain the token.
    agent.child.kill().unwrap();
    let mut log = String::new();
    agent.child.stderr.take().unwrap().read_to_string(&mut log).unwrap();
    assert!(log.contains("127.0.0.1") && !log.contains(TOKEN));
}
