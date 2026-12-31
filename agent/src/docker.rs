//! Optional container list from one fixed, read-only `docker ps` command.

use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::process::Command;

use crate::config::TOKEN_VAR;

const INTERVAL: Duration = Duration::from_secs(15);
const TIMEOUT: Duration = Duration::from_secs(5);
/// Only these four fields are requested; commands, labels and mounts are not.
const FORMAT: &str = r#"{"name":{{json .Names}},"state":{{json .State}},"status":{{json .Status}},"image":{{json .Image}}}"#;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Container {
    name: String,
    state: String,
    status: String,
    image: String,
}

pub async fn poll(shared: Arc<Mutex<Vec<Container>>>) {
    let mut last_error = None;
    loop {
        let (containers, error) = match list().await {
            Ok(containers) => (containers, None),
            Err(error) => (Vec::new(), Some(error)),
        };
        *shared.lock().unwrap() = containers;
        if error != last_error {
            match &error {
                Some(e) => eprintln!("baymeter-agent: container list unavailable: {e}"),
                None => eprintln!("baymeter-agent: container list available again"),
            }
            last_error = error;
        }
        tokio::time::sleep(INTERVAL).await;
    }
}

async fn list() -> Result<Vec<Container>, String> {
    let child = Command::new("docker")
        .args(["ps", "--all", "--format", FORMAT])
        .env_remove(TOKEN_VAR)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(TIMEOUT, child)
        .await
        .map_err(|_| "docker ps timed out".to_owned())?
        .map_err(|e| format!("cannot run docker: {e}"))?;
    if !output.status.success() {
        return Err(format!("docker ps failed ({})", output.status));
    }
    parse(&output.stdout)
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
}
