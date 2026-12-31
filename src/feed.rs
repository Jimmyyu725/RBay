use crate::i18n::msg;
use crate::model::*;
use serde::de::DeserializeOwned;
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
    pub latency: u128,
    next: Option<Instant>,
}

impl Status {
    pub fn due(&self) -> bool {
        !self.busy && self.next.is_none_or(|next| Instant::now() >= next)
    }

    pub fn start(&mut self, feed: Feed) {
        self.busy = true;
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

    pub fn problem(&self, feed: Feed) -> Option<&str> {
        if let Some(error) = &self.state(feed).error {
            return Some(error);
        }
        match feed {
            Feed::Live
                if self
                    .live
                    .as_ref()
                    .is_some_and(|l| (now() - l.sample.t).abs() > 15.) =>
            {
                Some(msg::stale_live())
            }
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

pub fn read(client: &ureq::Agent, feed: Feed, remote: &Remote) -> Result<Payload, String> {
    let mut request = client
        .get(format!("{}{}", remote.profile.url, feed.path()))
        .header("Accept", "application/json")
        .header("Cache-Control", "no-cache");
    if let Some(token) = &remote.token {
        let mut h = ureq::http::HeaderValue::from_str(&format!("Bearer {token}"))
            .map_err(|_| msg::token_format())?;
        h.set_sensitive(true);
        request = request.header("Authorization", h);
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
}
