//! Optional Docker monitoring and separately enabled container actions.

use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Deserializer, Serialize};
use tokio::process::Command;
use tokio::sync::Semaphore;
use tokio::time::timeout;

use crate::config::TOKEN_VAR;

const INTERVAL: Duration = Duration::from_secs(15);
const TIMEOUT: Duration = Duration::from_secs(5);
const JOB_LIMIT: Duration = Duration::from_secs(600);
const FORMAT: &str = r#"{"name":{{json .Names}},"state":{{json .State}},"status":{{json .Status}},"image":{{json .Image}}}"#;
const MANAGE_FORMAT: &str = r#"{"name":{{json .Names}},"state":{{json .State}},"status":{{json .Status}},"image":{{json .Image}},"id":{{json .ID}}}"#;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Container {
    name: String,
    state: String,
    status: String,
    image: String,
    #[serde(default, deserialize_with = "container_id", skip_serializing_if = "Option::is_none")]
    id: Option<String>,
}

fn valid_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn container_id<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    // A malformed ID disables actions on that row only.
    let value = serde_json::Value::deserialize(d)?;
    Ok(value.as_str().filter(|id| valid_id(id)).map(str::to_owned))
}

#[derive(Clone, Copy)]
pub enum Action {
    Start,
    Stop,
    Restart,
}

impl Action {
    fn verb(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
        }
    }
}

#[derive(Debug)]
pub enum Failure {
    NotFound,
    Busy,
    AutoRemove,
    Docker(String),
}

#[derive(Default)]
struct Cache {
    generation: u64,
    rows: Vec<Container>,
}

impl Cache {
    fn publish_poll(&mut self, generation: u64, rows: Vec<Container>) {
        if self.generation == generation {
            self.rows = rows;
        }
    }

    fn publish_action(&mut self, rows: Vec<Container>) {
        self.generation += 1;
        self.rows = rows;
    }

    fn find(&self, id: &str) -> Option<Container> {
        self.rows.iter().find(|row| row.id.as_deref() == Some(id)).cloned()
    }
}

pub type Job = tokio::task::JoinHandle<Result<Option<Container>, Failure>>;

pub struct Containers {
    cache: Mutex<Cache>,
    gate: Option<Arc<Semaphore>>,
}

impl Containers {
    pub fn new(manage: bool) -> Self {
        Self { cache: Mutex::default(), gate: manage.then(|| Arc::new(Semaphore::new(1))) }
    }

    pub fn managed(&self) -> bool {
        self.gate.is_some()
    }

    pub fn snapshot(&self) -> Vec<Container> {
        self.cache.lock().unwrap().rows.clone()
    }

    pub async fn poll(self: Arc<Self>) {
        let mut last_error = None;
        loop {
            let generation = self.cache.lock().unwrap().generation;
            let (containers, error) = match list(self.managed()).await {
                Ok(containers) => (containers, None),
                Err(error) => (Vec::new(), Some(error)),
            };
            self.cache.lock().unwrap().publish_poll(generation, containers);
            if error != last_error {
                match &error {
                    Some(e) => eprintln!("rbay-agent: container list unavailable: {e}"),
                    None => eprintln!("rbay-agent: container list available again"),
                }
                last_error = error;
            }
            tokio::time::sleep(INTERVAL).await;
        }
    }

    // The HTTP handler only waits on this job. Dropping its handle doesn't cancel the
    // command, release the permit early, or skip the authoritative post-action read.
    pub fn launch(self: &Arc<Self>, id: String, action: Action) -> Result<Job, Failure> {
        let gate = self.gate.as_ref().ok_or(Failure::NotFound)?;
        if !valid_id(&id) {
            return Err(Failure::NotFound);
        }
        let permit = gate.clone().try_acquire_owned().map_err(|_| Failure::Busy)?;
        let target = self.cache.lock().unwrap().find(&id).ok_or(Failure::NotFound)?;
        let shared = self.clone();
        Ok(tokio::spawn(async move {
            let _permit = permit;
            let started = Instant::now();
            let outcome = timeout(JOB_LIMIT, async {
                let result = execute(action, &id).await;
                let rows = list(true).await.unwrap_or_default();
                (result, rows)
            })
            .await;
            let (result, rows) = outcome.unwrap_or_else(|_| {
                (Err(Failure::Docker("docker action timed out".into())), Vec::new())
            });
            let mut cache = shared.cache.lock().unwrap();
            cache.publish_action(rows);
            let result = result.map(|_| cache.find(&id));
            drop(cache);
            let outcome = match &result {
                Ok(Some(_)) => "ok",
                Ok(None) => "unconfirmed",
                Err(Failure::AutoRemove) => "auto-remove refused",
                Err(_) => "failed",
            };
            eprintln!(
                "rbay-agent: container={} id={} action={} result={} elapsed_ms={}",
                clean(&target.name),
                &id[..12],
                action.verb(),
                outcome,
                started.elapsed().as_millis()
            );
            result
        }))
    }
}

fn clean(message: &str) -> String {
    message.chars().filter(|c| !c.is_control()).take(300).collect::<String>().trim().to_owned()
}

fn docker(args: &[&str]) -> Command {
    let mut command = Command::new("docker");
    command.args(args).env_remove(TOKEN_VAR).stdin(Stdio::null()).kill_on_drop(true);
    command
}

async fn checked(args: &[&str]) -> Result<Vec<u8>, Failure> {
    let out = docker(args)
        .output()
        .await
        .map_err(|e| Failure::Docker(format!("cannot run docker: {e}")))?;
    if !out.status.success() {
        let detail = clean(&String::from_utf8_lossy(&out.stderr));
        return Err(Failure::Docker(if detail.is_empty() {
            format!("docker {} failed ({})", args[0], out.status)
        } else {
            detail
        }));
    }
    Ok(out.stdout)
}

async fn execute(action: Action, id: &str) -> Result<(), Failure> {
    // Docker resolves names before short IDs. Never pass a prefix to any command,
    // and verify the inspected identity as well as the AutoRemove flag.
    if !valid_id(id) {
        return Err(Failure::NotFound);
    }
    let output = timeout(
        TIMEOUT,
        checked(&[
            "inspect",
            "--type",
            "container",
            "--format",
            "{{.Id}} {{.HostConfig.AutoRemove}}",
            id,
        ]),
    )
    .await
    .map_err(|_| Failure::Docker("docker inspect timed out".into()))??;
    let value = std::str::from_utf8(&output)
        .ok()
        .and_then(|s| s.trim().split_once(' '))
        .ok_or_else(|| Failure::Docker("invalid container inspection".into()))?;
    if value.0 != id {
        return Err(Failure::NotFound);
    }
    match value.1 {
        "true" if matches!(action, Action::Stop | Action::Restart) => {
            return Err(Failure::AutoRemove);
        }
        "true" | "false" => {}
        _ => return Err(Failure::Docker("invalid AutoRemove flag".into())),
    }
    checked(&[action.verb(), value.0]).await?;
    Ok(())
}

async fn list(manage: bool) -> Result<Vec<Container>, String> {
    let format = if manage { MANAGE_FORMAT } else { FORMAT };
    let mut ps = docker(&["ps", "--all"]);
    if manage {
        ps.arg("--no-trunc");
    }
    let child = ps.args(["--format", format]).output();
    let output = timeout(TIMEOUT, child)
        .await
        .map_err(|_| "docker ps timed out".to_owned())?
        .map_err(|e| format!("cannot run docker: {e}"))?;
    if !output.status.success() {
        return Err(format!("docker ps failed ({})", output.status));
    }
    let mut rows = parse(&output.stdout)?;
    if !manage {
        for row in &mut rows {
            row.id = None;
        }
    }
    Ok(rows)
}

fn parse(stdout: &[u8]) -> Result<Vec<Container>, String> {
    stdout
        .split(|b| *b == b'\n')
        .filter(|line| !line.trim_ascii().is_empty())
        .map(|line| serde_json::from_slice(line).map_err(|_| "unexpected docker ps output".into()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lines() {
        let out = br#"{"name":"web","state":"running","status":"Up 2 hours","image":"nginx:1"}
{"name":"job","state":"exited","status":"Exited (0) 1 day ago","image":"busybox"}
"#;
        let containers = parse(out).unwrap();
        assert_eq!(containers.len(), 2);
        assert_eq!(containers[0].name, "web");
        assert_eq!(containers[1].state, "exited");
        assert_eq!(parse(b"").unwrap(), []);
        assert!(parse(b"oops").is_err());
    }

    #[test]
    fn malformed_ids_do_not_break_monitoring() {
        for id in [r#""ABCDEF123456""#, r#""abc""#, r#""1234-5678901""#, "42", "null"] {
            let line =
                format!(r#"{{"name":"a","state":"created","status":"","image":"b","id":{id}}}"#);
            let rows = parse(line.as_bytes()).unwrap();
            assert_eq!(rows[0].id, None);
            assert!(serde_json::to_value(&rows[0]).unwrap().get("id").is_none());
        }
        assert!(!valid_id("0123456789ab"));
        assert!(valid_id(&"f".repeat(64)));
        assert!(!valid_id(&"f".repeat(65)));
    }

    #[test]
    fn stale_poll_loses_to_action() {
        let mut cache = Cache::default();
        let prior = cache.generation;
        let current =
            parse(br#"{"name":"a","state":"exited","status":"","image":"b","id":"123456789abc"}"#)
                .unwrap();
        cache.publish_action(current.clone());
        cache.publish_poll(prior, vec![]);
        assert_eq!(cache.rows, current);
        cache.publish_poll(cache.generation, vec![]);
        assert!(cache.rows.is_empty());
    }

    #[test]
    fn errors_are_single_line_and_bounded_by_characters() {
        assert_eq!(clean(" \nfail\r\t\x1b! "), "fail!");
        assert_eq!(clean(&"界".repeat(350)), "界".repeat(300));
    }
}
