//! Startup configuration, read once from the environment.

use serde_json::Value;
use subtle::ConstantTimeEq;

pub const TOKEN_VAR: &str = "BAYMETER_TOKEN";
const DEFAULT_PORT: u16 = 8791;
const MIN_TOKEN_LEN: usize = 24;
const MAX_SERVICES_BYTES: u64 = 64 * 1024;

/// Bearer token. Deliberately has no `Debug` or `Display` implementation.
pub struct Token(String);

impl Token {
    fn parse(raw: String) -> Result<Self, String> {
        if raw.len() < MIN_TOKEN_LEN || !raw.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(format!(
                "{TOKEN_VAR} must be at least {MIN_TOKEN_LEN} ASCII characters without whitespace"
            ));
        }
        Ok(Self(raw))
    }

    pub fn matches(&self, candidate: &[u8]) -> bool {
        self.0.as_bytes().ct_eq(candidate).into()
    }
}

pub struct Config {
    pub port: u16,
    pub token: Token,
    pub docker: bool,
    pub services: Value,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|name| {
            std::env::var_os(name)
                // The error would carry the raw value, so replace it.
                .map(|v| v.into_string().map_err(|_| format!("{name} is not valid UTF-8")))
                .transpose()
        })
    }

    fn from_lookup(
        lookup: impl Fn(&str) -> Result<Option<String>, String>,
    ) -> Result<Self, String> {
        let token = lookup(TOKEN_VAR)?.ok_or_else(|| format!("{TOKEN_VAR} is required"))?;
        let port = match lookup("BAYMETER_PORT")? {
            None => DEFAULT_PORT,
            Some(raw) => raw
                .parse()
                .ok()
                .filter(|port| *port != 0)
                .ok_or("BAYMETER_PORT must be a number from 1 to 65535")?,
        };
        let docker = match lookup("BAYMETER_DOCKER")?.as_deref() {
            None | Some("" | "0" | "false") => false,
            Some("1" | "true") => true,
            Some(_) => return Err("BAYMETER_DOCKER must be 1 or 0".into()),
        };
        let services = match lookup("BAYMETER_SERVICES_FILE")? {
            None => Value::Array(Vec::new()),
            Some(path) => load_services(&path)?,
        };
        Ok(Self { port, token: Token::parse(token)?, docker, services })
    }
}

fn load_services(path: &str) -> Result<Value, String> {
    let size = std::fs::metadata(path)
        .map_err(|e| format!("cannot read BAYMETER_SERVICES_FILE: {e}"))?
        .len();
    if size > MAX_SERVICES_BYTES {
        return Err("BAYMETER_SERVICES_FILE is larger than 64 KiB".into());
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read BAYMETER_SERVICES_FILE: {e}"))?;
    parse_services(&text)
}

fn parse_services(text: &str) -> Result<Value, String> {
    // Only the position is reported; serde messages can quote file content.
    let value: Value = serde_json::from_str(text).map_err(|e| {
        format!(
            "BAYMETER_SERVICES_FILE is not valid JSON (line {}, column {})",
            e.line(),
            e.column()
        )
    })?;
    match &value {
        Value::Array(items) if items.iter().all(Value::is_object) => Ok(value),
        _ => Err("BAYMETER_SERVICES_FILE must contain a JSON array of objects".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "abcdefghijklmnopqrstuvwx";

    fn load(vars: &[(&str, &str)]) -> Result<Config, String> {
        Config::from_lookup(|name| {
            Ok(vars.iter().find(|(k, _)| *k == name).map(|(_, v)| v.to_string()))
        })
    }

    #[test]
    fn defaults() {
        let config = load(&[(TOKEN_VAR, GOOD)]).ok().unwrap();
        assert_eq!(config.port, 8791);
        assert!(!config.docker);
        assert_eq!(config.services, serde_json::json!([]));
    }

    #[test]
    fn rejects_weak_tokens_without_echoing_them() {
        assert!(load(&[]).is_err());
        for bad in [
            "",
            "short-secret",
            &GOOD[1..],
            "abcdefghijkl mnopqrstuvwxyz",
            "abcdefghijklmnopqrstuvwxyz\n",
            "abcdefghijklmnopqrstuvwxyzé",
        ] {
            let error = load(&[(TOKEN_VAR, bad)]).err().unwrap();
            assert!(bad.is_empty() || !error.contains(bad));
        }
    }

    #[test]
    fn rejects_bad_port_and_docker_switch() {
        for port in ["0", "65536", "-1", "abc", ""] {
            assert!(load(&[(TOKEN_VAR, GOOD), ("BAYMETER_PORT", port)]).is_err());
        }
        assert!(load(&[(TOKEN_VAR, GOOD), ("BAYMETER_DOCKER", "maybe")]).is_err());
        assert!(load(&[(TOKEN_VAR, GOOD), ("BAYMETER_DOCKER", "1")]).ok().unwrap().docker);
    }

    #[test]
    fn token_comparison_is_exact() {
        let token = Token::parse(GOOD.into()).ok().unwrap();
        assert!(token.matches(GOOD.as_bytes()));
        assert!(!token.matches(&GOOD.as_bytes()[1..]));
        assert!(!token.matches(b""));
    }

    #[test]
    fn services_must_be_an_array_of_objects() {
        assert!(parse_services(r#"[{"name":"web"}]"#).is_ok());
        for bad in ["{}", "[1]", "\"x\"", "not json"] {
            assert!(parse_services(bad).is_err());
        }
    }
}
