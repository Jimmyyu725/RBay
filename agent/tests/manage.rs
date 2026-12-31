//! Exercise the real HTTP server with only the strict local Docker double on PATH.
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const ID: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const TOKEN: &str = "fixture-only-0123456789abcdef";
const STOP: &str =
    "/api/containers/0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef/stop";
const LIVE: &str = "/metrics/live";
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn command() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_rbay-agent"));
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures:/usr/bin:/bin");
    cmd.env_clear().env("PATH", path).env("RBAY_TOKEN", TOKEN);
    cmd
}

fn until(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !ready() {
        assert!(Instant::now() < deadline, "timed out waiting for test agent");
        sleep(Duration::from_millis(30));
    }
}

struct Agent {
    child: Child,
    port: u16,
    dir: PathBuf,
}

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl Agent {
    fn start(docker: bool, manage: bool) -> Self {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target").join(format!(
            "manage-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(dir.parent().unwrap()).unwrap();
        fs::create_dir(&dir).unwrap();
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let mut cmd = command();
        if docker {
            cmd.env("RBAY_DOCKER", "1");
        }
        if manage {
            cmd.env("RBAY_MANAGE", "containers");
        }
        let child = cmd
            .env("RBAY_PORT", port.to_string())
            .env("RBAY_FIXTURE", &dir)
            .stderr(fs::File::create(dir.join("log")).unwrap())
            .spawn()
            .unwrap();
        let agent = Self { child, port, dir };
        until(|| agent.log().contains(&format!("listening on http://127.0.0.1:{port}")));
        if docker {
            until(|| agent.info()["containers"][0]["name"] == "rbay-test");
        }
        agent
    }

    fn log(&self) -> String {
        fs::read_to_string(self.dir.join("log")).unwrap()
    }

    fn calls(&self) -> String {
        fs::read_to_string(self.dir.join("calls")).unwrap_or_default()
    }

    fn send(&self, method: &str, path: &str, token: &str) -> TcpStream {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        write!(stream, "{method} {path} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        stream
    }

    fn request(&self, method: &str, path: &str, token: &str, status: u16) -> Value {
        let mut buf = String::new();
        self.send(method, path, token).read_to_string(&mut buf).unwrap();
        let (head, body) = buf.split_once("\r\n\r\n").unwrap();
        assert!(head.starts_with(&format!("HTTP/1.1 {status} ")), "{path}: {head}");
        assert!(head.to_ascii_lowercase().contains("cache-control: no-store"));
        serde_json::from_str(body).unwrap()
    }

    fn info(&self) -> Value {
        self.request("GET", LIVE, TOKEN, 200)["info"].take()
    }

    fn post(&self, path: &str, status: u16) -> Value {
        self.request("POST", path, TOKEN, status)
    }
}

#[test]
fn invalid_settings_exit_two() {
    for (docker, manage) in
        [("0", "containers"), ("true", "containers"), ("1", "1"), ("1", "other")]
    {
        let out = command().env("RBAY_DOCKER", docker).env("RBAY_MANAGE", manage).output().unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(!String::from_utf8_lossy(&out.stderr).contains(TOKEN));
    }
}

#[test]
fn management_requires_both_switches() {
    for docker in [false, true] {
        let agent = Agent::start(docker, false);
        let info = agent.info();
        assert!(info.get("manage").is_none());
        assert!(info["containers"].as_array().unwrap().iter().all(|row| row.get("id").is_none()));
        agent.post(STOP, 404);
        assert_eq!(agent.calls().is_empty(), !docker);
        assert!(
            agent
                .calls()
                .lines()
                .all(|line| line.starts_with("ps --all ") && !line.contains(".ID"))
        );
        assert!(!agent.dir.join("leaked").exists());
    }
}

#[test]
fn protected_route_rejects_bad_methods_ids_and_actions_before_docker() {
    let agent = Agent::start(true, true);
    let info = agent.info();
    assert_eq!(info["manage"], json!(["containers"]));
    assert_eq!(info["containers"][0]["id"], ID);
    assert!(info["containers"][3].get("id").is_none());
    let calls = agent.calls();
    agent.request("POST", STOP, "wrong", 401);
    agent.request("GET", STOP, TOKEN, 405);
    for suffix in [
        &format!("{ID}/exec"),
        &format!("{ID}/STOP"),
        "--help/start",
        "rbay-test/stop",
        "0123456789ab/stop",
        "FFFFFFFFFFFF/start",
        "0123456789a/start",
        &format!("{ID}c/stop"),
        "ffffffffffff/stop",
        &format!("{ID}%20/start"),
        "invalid/stop",
    ] {
        agent.post(&format!("/api/containers/{suffix}"), 404);
    }
    assert_eq!(agent.calls(), calls);
}

#[test]
fn actions_reread_before_returning_and_keep_secrets_out_of_children_and_logs() {
    let agent = Agent::start(true, true);
    for (action, expected) in [("stop", "exited"), ("start", "running"), ("restart", "running")] {
        let body = agent.post(&format!("/api/containers/{ID}/{action}"), 200);
        assert_eq!(body["container"]["state"], expected);
        assert_eq!(body["container"], agent.info()["containers"][0]);
        assert!(agent.calls().contains(&format!("{action} {ID}\nps --all")));
        assert!(agent.log().contains(&format!(
            "container=rbay-test id=0123456789ab action={action} result=ok elapsed_ms="
        )));
    }
    assert!(!agent.dir.join("leaked").exists());
    assert!(!agent.log().contains(TOKEN));
    fs::write(agent.dir.join("ps.fail"), "").unwrap();
    assert_eq!(agent.post(STOP, 200), json!({"container": null}));
    assert_eq!(agent.info()["containers"], json!([]));
}

#[test]
fn stop_and_restart_fail_closed_and_command_errors_have_detail() {
    let agent = Agent::start(true, true);
    agent.post(
        "/api/containers/1111111111111111111111111111111111111111111111111111111111111111/stop",
        422,
    );
    agent.post(
        "/api/containers/1111111111111111111111111111111111111111111111111111111111111111/restart",
        422,
    );
    assert_eq!(agent.info()["containers"][1]["state"], "running");
    for marker in ["inspect.fail", "inspect.invalid", "inspect.badflag"] {
        fs::write(agent.dir.join(marker), "").unwrap();
        assert!(agent.post(STOP, 500)["detail"].is_string());
        assert!(agent.post(&STOP.replace("/stop", "/restart"), 500)["detail"].is_string());
        fs::remove_file(agent.dir.join(marker)).unwrap();
    }
    assert!(
        !agent
            .calls()
            .lines()
            .any(|line| line.starts_with("stop ") || line.starts_with("restart "))
    );
    let failed = agent.post(
        "/api/containers/2222222222222222222222222222222222222222222222222222222222222222/start",
        500,
    );
    assert_eq!(failed["detail"], "test: port already in use");
    assert_eq!(failed["error"], "docker failed");
}

#[test]
fn disconnect_does_not_unlock_or_cancel_the_job() {
    let agent = Agent::start(true, true);
    fs::write(agent.dir.join("hold"), "").unwrap();
    let stream = agent.send("POST", STOP, TOKEN);
    until(|| agent.dir.join("entered").exists());
    drop(stream);
    agent.post(&format!("/api/containers/{ID}/restart"), 409);
    assert_eq!(agent.info()["containers"][0]["state"], "running");
    fs::remove_file(agent.dir.join("hold")).unwrap();
    until(|| agent.info()["containers"][0]["state"] == "exited");
    assert!(!agent.calls().contains("restart"));
    agent.post(&format!("/api/containers/{ID}/start"), 200);
}

#[test]
fn refuses_id_mismatches_before_any_mutation() {
    let agent = Agent::start(true, true);
    fs::write(agent.dir.join("inspect.mismatch"), "").unwrap();
    for action in ["start", "stop", "restart"] {
        agent.post(&STOP.replace("/stop", &format!("/{action}")), 404);
    }
    assert!(
        agent.calls().lines().all(|line| line.starts_with("ps ") || line.starts_with("inspect "))
    );
    assert_eq!(agent.info()["containers"][0]["state"], "running");
}
