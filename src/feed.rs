use crate::i18n::msg;
use crate::model::*;
use serde::{Deserialize, de::DeserializeOwned};
use std::time::{Duration, Instant};

use crate::config::{self, Remote};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feed {
    Live,
    Storage,
    History,
    Traffic,
    Services,
}

impl Feed {
    pub const ALL: [Self; 5] = [
        Self::Live,
        Self::Storage,
        Self::History,
        Self::Traffic,
        Self::Services,
    ];
    pub fn path(self) -> &'static str {
        match self {
            Self::Live => "/metrics/live",
            Self::Storage => "/storage.json",
            Self::History => "/metrics/history?range=3600",
            Self::Traffic => "/metrics/traffic",
            Self::Services => "/api/services",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Live => msg::feed_live(),
            Self::Storage => msg::feed_capacity(),
            Self::History => msg::feed_history(),
            Self::Traffic => msg::feed_traffic(),
            Self::Services => msg::feed_services(),
        }
    }
    pub fn interval(self) -> u64 {
        match self {
            Self::Live => 2,
            Self::Storage => 30,
            Self::Traffic => 60,
            Self::History | Self::Services => 300,
        }
    }
}

#[derive(Default)]
pub struct Status {
    pub updated: Option<f64>,
    pub error: Option<String>,
    pub busy: bool,
    pub sequence: u64,
    pub latency: u128,
    next: Option<Instant>,
}

impl Status {
    pub fn due(&self) -> bool {
        !self.busy && self.next.is_none_or(|next| Instant::now() >= next)
    }

    pub fn start(&mut self, feed: Feed) {
        self.busy = true;
        self.sequence += 1;
        self.next = Some(Instant::now() + Duration::from_secs(feed.interval()));
    }
}

#[derive(Default)]
pub struct Store {
    pub status: [Status; 5],
    pub live: Option<Live>,
    pub timeline: Timeline,
    pub storage: Option<Storage>,
    pub traffic: Option<Traffic>,
    pub services: Vec<Service>,
}

impl Store {
    pub fn state(&self, feed: Feed) -> &Status {
        &self.status[feed as usize]
    }

    pub fn live_stale(&self) -> bool {
        self.live
            .as_ref()
            .is_some_and(|l| (now() - l.sample.t).abs() > 15.)
    }

    pub fn problem(&self, feed: Feed) -> Option<&str> {
        if let Some(error) = &self.state(feed).error {
            return Some(error);
        }
        match feed {
            Feed::Live if self.live_stale() => Some(msg::stale_live()),
            Feed::Storage
                if self
                    .storage
                    .as_ref()
                    .is_some_and(|s| (now() - s.checked).abs() > 120.) =>
            {
                Some(msg::stale_capacity())
            }
            _ => None,
        }
    }

    pub fn actions(
        &self,
        remote: Option<&Remote>,
        row: &Container,
        busy: bool,
    ) -> &'static [ContainerAction] {
        use ContainerAction::*;
        if busy
            || !remote.is_some_and(|r| r.token.is_some() && !r.profile.portal)
            || !self
                .live
                .as_ref()
                .is_some_and(|l| l.info.manages_containers())
            || self.problem(Feed::Live).is_some()
            || !row.id.as_deref().is_some_and(valid_container_id)
        {
            return &[];
        }
        match row.state.as_str() {
            "running" => &[Restart, Stop],
            "created" | "exited" => &[Start],
            "restarting" => &[Stop],
            _ => &[],
        }
    }

    pub fn finish(&mut self, feed: Feed, result: Result<Payload, String>, elapsed: Duration) {
        let s = &mut self.status[feed as usize];
        s.busy = false;
        s.latency = elapsed.as_millis();
        let data = match result {
            Ok(v) => v,
            Err(error) => {
                s.error = Some(error);
                s.next = Some(
                    Instant::now() + Duration::from_secs(if feed == Feed::Live { 4 } else { 20 }),
                );
                return;
            }
        };
        s.error = None;
        s.updated = Some(now());
        match data {
            Payload::Live(l) => {
                if self
                    .live
                    .as_ref()
                    .is_some_and(|p| l.sample.t - p.sample.t > 30.)
                {
                    self.status[Feed::History as usize].next = None;
                }
                self.timeline.push(Frame::from(&l.sample));
                self.live = Some(*l);
            }
            Payload::Storage(v) => self.storage = Some(v),
            Payload::History(v) => self.timeline.archive(v),
            Payload::Traffic(v) => self.traffic = Some(v),
            Payload::Services(v) => self.services = v,
        }
    }
}

pub enum Payload {
    Live(Box<Live>),
    Storage(Storage),
    History(Vec<Frame>),
    Traffic(Traffic),
    Services(Vec<Service>),
}

pub fn client() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(8)))
        .timeout_connect(Some(Duration::from_secs(4)))
        .proxy(None)
        .max_redirects(0)
        .build()
        .into()
}

fn failure(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(401) => msg::invalid_token().into(),
        ureq::Error::StatusCode(403) => msg::forbidden().into(),
        ureq::Error::StatusCode(code) => msg::http_status(code),
        ureq::Error::Timeout(_) => msg::timeout().into(),
        _ => msg::unreachable().into(),
    }
}

fn bearer(token: &str) -> Result<ureq::http::HeaderValue, &'static str> {
    let mut header = ureq::http::HeaderValue::from_str(&format!("Bearer {token}"))
        .map_err(|_| msg::token_format())?;
    header.set_sensitive(true);
    Ok(header)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerAction {
    Start,
    Stop,
    Restart,
}

impl ContainerAction {
    pub fn verb(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Start => msg::container_start(),
            Self::Stop => msg::container_stop(),
            Self::Restart => msg::container_restart(),
        }
    }

    fn expected(self) -> &'static str {
        match self {
            Self::Start | Self::Restart => "running",
            Self::Stop => "exited",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ActionResult {
    Complete,
    Current(String),
    Pending,
    Unknown,
    Http(u16),
    Docker(String),
}

impl ActionResult {
    pub fn message(&self) -> String {
        match self {
            Self::Complete => msg::action_done().into(),
            Self::Current(state) => msg::action_current(container_state(state)),
            Self::Pending => msg::action_pending().into(),
            Self::Unknown => msg::action_unknown().into(),
            Self::Http(401) => msg::invalid_token().into(),
            Self::Http(403) => msg::forbidden().into(),
            Self::Http(404) => msg::action_missing().into(),
            Self::Http(409) => msg::action_busy().into(),
            Self::Http(422) => msg::action_autoremove().into(),
            Self::Http(code) => msg::http_status(code),
            Self::Docker(detail) => msg::action_error(detail),
        }
    }
}

pub fn manage(remote: &Remote, id: &str, action: ContainerAction) -> ActionResult {
    use ActionResult::*;
    let Some(token) = remote.token.as_deref().filter(|_| !remote.profile.portal) else {
        return Http(401);
    };
    let Ok(auth) = bearer(token) else {
        return Http(401);
    };
    if !valid_container_id(id) {
        return Http(404);
    }

    // One fresh connection, no redirects, no retries. A lost response isn't evidence of failure.
    let url = format!(
        "{}/api/containers/{id}/{}",
        remote.profile.url,
        action.verb()
    );
    let Ok(mut response) = client()
        .post(url)
        .config()
        .timeout_global(Some(Duration::from_secs(45)))
        .http_status_as_error(false)
        .build()
        .header("Authorization", auth)
        .header("Accept", "application/json")
        .send_empty()
    else {
        return Unknown;
    };
    let code = response.status().as_u16();
    let Ok(body) = response
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_vec()
    else {
        return Unknown;
    };
    let json = serde_json::from_slice::<serde_json::Value>(&body).unwrap_or_default();
    match code {
        200 => match json.get("container") {
            Some(serde_json::Value::Null) => Pending,
            Some(value) => match Container::deserialize(value) {
                Ok(row) if row.id.as_deref() == Some(id) => {
                    if row.state == action.expected() {
                        Complete
                    } else {
                        Current(row.state)
                    }
                }
                _ => Unknown,
            },
            None => Unknown,
        },
        202 => Pending,
        500 => match json.get("detail").and_then(|v| v.as_str()) {
            Some(detail) => Docker(
                detail
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(300)
                    .collect(),
            ),
            None => Http(500),
        },
        300..=399 | 502..=504 => Unknown,
        _ => Http(code),
    }
}

pub fn read(client: &ureq::Agent, feed: Feed, remote: &Remote) -> Result<Payload, String> {
    let mut request = client
        .get(format!("{}{}", remote.profile.url, feed.path()))
        .header("Accept", "application/json")
        .header("Cache-Control", "no-cache");
    if let Some(token) = &remote.token {
        request = request.header("Authorization", bearer(token)?);
    }
    let mut response = request.call().map_err(failure)?;
    if !response.status().is_success() {
        return Err(msg::no_redirect().into());
    }
    let body = response
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_to_vec()
        .map_err(failure)?;
    let mut payload = decode(feed, &body)?;
    if let Payload::Services(services) = &mut payload {
        // The remote cannot add an external service unless the user explicitly configured it.
        services.retain_mut(|s| {
            if !config::same_origin(&remote.profile.url, &s.href) {
                return false;
            }
            let Some(url) = config::service_link(&s.href) else {
                return false;
            };
            s.href = url;
            true
        });
        services.truncate(100);
    }
    Ok(payload)
}

fn parse<T: DeserializeOwned>(data: &[u8]) -> Result<T, String> {
    serde_json::from_slice(data).map_err(|_| msg::malformed().into())
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum DirectoryItem {
    Group(ServiceGroup),
    Link(Service),
}

fn decode(feed: Feed, data: &[u8]) -> Result<Payload, String> {
    Ok(match feed {
        Feed::Live => {
            let live: Live = parse(data).map_err(|e| {
                if serde_json::from_slice::<serde_json::Value>(data)
                    .ok()
                    .is_some_and(|v| v.get("sample").is_some_and(|s| s.is_null()))
                {
                    msg::waiting_first().to_owned()
                } else {
                    e
                }
            })?;
            if live.info.host.trim().is_empty()
                || live.info.host.chars().any(char::is_control)
                || live.info.host.len() > 255
                || live.info.containers.len() > 2000
                || live.sample.cores.len() > 4096
            {
                return Err(msg::malformed_host().into());
            }
            if (now() - live.sample.t).abs() > 15. {
                return Err(msg::stale_clock().into());
            }
            Payload::Live(Box::new(live))
        }
        Feed::Storage => {
            let mut storage: Storage = parse(data)?;
            storage.items.sort_by_key(|d| std::cmp::Reverse(d.bytes));
            Payload::Storage(storage)
        }
        Feed::History => {
            Payload::History(parse::<History>(data)?.frames().ok_or(msg::bad_columns())?)
        }
        Feed::Traffic => Payload::Traffic(parse(data)?),
        Feed::Services => Payload::Services(
            parse::<Vec<DirectoryItem>>(data)?
                .into_iter()
                .flat_map(|g| match g {
                    DirectoryItem::Group(group) => group.services,
                    DirectoryItem::Link(link) => vec![link],
                })
                .filter(|s| !s.name.is_empty() && s.name.len() < 256 && s.description.len() < 1024)
                .collect(),
        ),
    })
}

pub fn probe(remote: Option<&Remote>) -> std::process::ExitCode {
    let agent = client();
    let mut store = Store::default();
    let mut ok = true;
    for feed in Feed::ALL {
        let start = Instant::now();
        let result = match remote {
            None => Ok(crate::demo::sample(feed)),
            Some(server) => read(&agent, feed, server),
        };
        store.finish(feed, result, start.elapsed());
        let message = store.problem(feed).unwrap_or("OK");
        println!("{}: {message}", feed.path());
        ok &= message == "OK";
    }
    println!(
        "source={} history={} containers={} services={} storage={} traffic={}",
        if remote.is_some() { "remote" } else { "demo" },
        store.timeline.window(3600).len(),
        store.live.as_ref().map_or(0, |s| s.info.containers.len()),
        store.services.len(),
        store.storage.is_some(),
        store.traffic.is_some()
    );
    if ok {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transient_failure_preserves_last_good_snapshot() {
        let mut store = Store::default();
        let data = br#"{"checked":1,"items":[]}"#;
        store.finish(Feed::Storage, decode(Feed::Storage, data), Duration::ZERO);
        assert_eq!(store.problem(Feed::Storage), Some(msg::stale_capacity()));
        store.finish(Feed::Storage, Err("offline".into()), Duration::ZERO);
        assert_eq!(store.problem(Feed::Storage), Some("offline"));
        assert!(store.storage.is_some());
        assert!(!store.state(Feed::Storage).due());
    }
    #[test]
    fn null_sample_and_malformed_history_are_errors() {
        assert!(decode(Feed::Live, br#"{"sample":null}"#).is_err());
        assert!(decode(Feed::History,br#"{"t":[2],"cpu":[0],"mem":[40],"memTotal":100,"rx":[0],"tx":[0],"rd":[0],"wr":[0],"temp":[]}"#).is_err());
        assert!(decode(Feed::History,br#"{"t":[2],"cpu":[0],"mem":[40],"memTotal":100,"rx":[0],"tx":[0],"rd":[0],"wr":[0],"temp":[null]}"#).is_ok());
    }
    #[test]
    fn simultaneous_refresh_is_coalesced() {
        let mut state = Status::default();
        assert!(state.due());
        state.start(Feed::Live);
        assert!(!state.due());
    }
    #[test]
    fn accepts_both_service_directory_formats() {
        let expected = br#"[{"services":[{"name":"one","href":"https://box.example.org/one"}]},{"name":"two","href":"https://box.example.org/two"}]"#;
        let Payload::Services(items) = decode(Feed::Services, expected).unwrap() else {
            unreachable!()
        };
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn access_denied_is_not_a_timeout() {
        assert_eq!(failure(ureq::Error::StatusCode(403)), msg::forbidden());
    }

    const ID: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const TEST_TOKEN: &str = "test-client-123456789abcdef";

    fn remote(url: &str, token: &str) -> Remote {
        Remote::new(
            config::Profile::new("Test", url, "", "", false).unwrap(),
            token,
        )
        .unwrap()
    }

    #[test]
    fn legacy_host_and_container_are_read_only() {
        let host: Host = serde_json::from_str(r#"{"host":"test","kernel":"linux","uptime":10,"cores":1,"load":[0,0,0],"containers":[{"name":"a","image":"b","state":"running","status":"Up"}]}"#).unwrap();
        assert!(!host.manages_containers());
        assert!(host.containers[0].id.is_none());
    }

    #[test]
    fn actions_require_fresh_live_token_capability_and_known_state() {
        use ContainerAction::*;
        let mut store = Store::default();
        store.finish(
            Feed::Live,
            Ok(crate::demo::sample(Feed::Live)),
            Duration::ZERO,
        );
        let server = remote(config::LOCAL, TEST_TOKEN);
        let portal = Remote::new(
            config::Profile::new("Portal", "https://example.org", "", "", true).unwrap(),
            "",
        )
        .unwrap();
        let mut c = store.live.as_mut().unwrap().info.containers.remove(0);
        assert!(store.actions(Some(&server), &c, false).is_empty());
        store
            .live
            .as_mut()
            .unwrap()
            .info
            .manage
            .push("containers".into());
        for id in [
            None,
            Some("../bogus".into()),
            Some("0123456789AB".into()),
            Some("0123456789ab".into()),
        ] {
            c.id = id;
            assert!(store.actions(Some(&server), &c, false).is_empty());
        }
        c.id = Some(ID.into());
        for (state, expected) in [
            ("running", &[Restart, Stop][..]),
            ("created", &[Start]),
            ("exited", &[Start]),
            ("restarting", &[Stop]),
            ("paused", &[]),
            ("dead", &[]),
            ("removing", &[]),
            ("other", &[]),
        ] {
            c.state = state.to_owned();
            assert_eq!(store.actions(Some(&server), &c, false), expected);
        }
        c.state = "running".to_owned();
        assert!(store.actions(None, &c, false).is_empty());
        assert!(store.actions(Some(&portal), &c, false).is_empty());
        assert!(store.actions(Some(&server), &c, true).is_empty());
        store.status[Feed::Live as usize].error = Some("offline".into());
        assert!(store.actions(Some(&server), &c, false).is_empty());
        store.status[Feed::Live as usize].error = None;
        store.live.as_mut().unwrap().sample.t -= 30.;
        assert!(store.actions(Some(&server), &c, false).is_empty());
    }

    #[test]
    fn no_post_without_token_or_valid_id() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let mut server = remote(
            &format!("http://{}", listener.local_addr().unwrap()),
            TEST_TOKEN,
        );
        assert_eq!(
            manage(&server, "../test", ContainerAction::Stop),
            ActionResult::Http(404)
        );
        server.token = None;
        assert_eq!(
            manage(&server, ID, ContainerAction::Stop),
            ActionResult::Http(401)
        );
        server.profile.portal = true;
        assert_eq!(
            manage(&server, ID, ContainerAction::Stop),
            ActionResult::Http(401)
        );
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }

    // Keep the listener alive until manage() returns so redirects and duplicate
    // writes are observable even on a dropped connection.
    fn stub(code: u16, body: &str) -> ActionResult {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = remote(&url, TEST_TOKEN);
        listener.set_nonblocking(true).unwrap();
        let job = std::thread::spawn(move || manage(&server, ID, ContainerAction::Start));
        let mut calls = 0;
        let deadline = Instant::now() + Duration::from_secs(5);
        while !job.is_finished() {
            assert!(Instant::now() < deadline, "client did not finish");
            let Ok((mut stream, _)) = listener.accept() else {
                std::thread::sleep(Duration::from_millis(2));
                continue;
            };
            calls += 1;
            // Accepted sockets inherit O_NONBLOCK on macOS.
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut lines = BufReader::new(&stream).lines().map(Result::unwrap);
            assert_eq!(
                lines.next().unwrap(),
                format!("POST /api/containers/{ID}/start HTTP/1.1")
            );
            let headers = lines.take_while(|s| !s.is_empty()).collect::<Vec<_>>();
            assert!(headers.iter().any(|h| h.eq_ignore_ascii_case(&format!("authorization: Bearer {TEST_TOKEN}"))));
            if code != 0 {
                write!(stream, "HTTP/1.1 {code} test\r\nConnection: close\r\nLocation: {url}/redirect\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            }
        }
        let result = job.join().unwrap();
        assert_eq!(calls, 1);
        result
    }

    #[test]
    fn post_outcomes_require_a_matching_authoritative_row() {
        use ActionResult::*;
        let running = r#"{"container":{"id":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef","name":"a","state":"running","image":"b","status":"Up"}}"#;
        assert_eq!(stub(200, running), Complete);
        assert_eq!(
            stub(200, &running.replace("running", "exited")),
            Current("exited".into())
        );
        assert_eq!(
            stub(
                200,
                &running.replace(
                    ID,
                    "1111111111111111111111111111111111111111111111111111111111111111"
                )
            ),
            Unknown
        );
        assert_eq!(stub(200, r#"{"container":null}"#), Pending);
        assert_eq!(stub(200, "bad json"), Unknown);
        assert_eq!(stub(202, r#"{"pending":true}"#), Pending);
        for code in [401, 403, 404, 405, 409, 422] {
            assert_eq!(stub(code, "{}"), Http(code));
        }
        assert_eq!(
            stub(500, r#"{"error":"docker failed","detail":"bad port"}"#),
            Docker("bad port".into())
        );
    }

    #[test]
    fn no_retries_no_redirects_and_no_false_failures() {
        for code in [0, 302, 307, 308, 502, 503, 504] {
            assert_eq!(stub(code, ""), ActionResult::Unknown);
        }
    }

    #[test]
    #[ignore = "requires the isolated loopback test agent, see scripts/test-manage.sh"]
    fn manage_round_trip() {
        use ContainerAction::*;
        let url = std::env::var("RBAY_TEST_URL").unwrap();
        let port = url
            .strip_prefix("http://127.0.0.1:")
            .unwrap()
            .parse::<u16>()
            .unwrap();
        assert_ne!(port, 0);
        let server = remote(&url, &std::env::var("RBAY_TEST_TOKEN").unwrap());
        let client = client();
        let read_target = || {
            let Payload::Live(live) = read(&client, Feed::Live, &server).unwrap() else {
                unreachable!()
            };
            assert!(live.info.manages_containers());
            let mut rows = live
                .info
                .containers
                .into_iter()
                .filter(|row| row.name == "rbay-test");
            let target = rows.next().expect("missing isolated test container");
            assert!(rows.next().is_none());
            target
        };
        let mut row = read_target();
        assert!(row.running());
        let id = row.id.clone().unwrap();
        for action in [Stop, Start, Restart] {
            assert_eq!(row.id.as_deref(), Some(id.as_str()));
            assert_eq!(manage(&server, &id, action), ActionResult::Complete);
            row = read_target();
            assert_eq!(row.id.as_deref(), Some(id.as_str()));
            assert_eq!(row.state, action.expected());
            println!("rbay-test: {} -> {} (Live)", action.verb(), row.state);
        }
    }
}
