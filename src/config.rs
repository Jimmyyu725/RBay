//! Only non-secret profile metadata is saved. Tokens are bound to an exact origin in memory.
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::{self, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::Arc,
};
use url::{Host, Url};

pub const LOCAL: &str = "http://127.0.0.1:8791";
const INVALID: &str = "地址无效。请输入 HTTPS 地址，或使用本机回环地址。";
const BAD_CONFIG: &str = "无法读取设备列表。请检查 RBay 的 servers.json，原文件已保留。";

fn base(input: &str) -> Result<Url, String> {
    let raw = input.trim();
    if raw.is_empty() || raw.chars().any(char::is_control) || raw.contains('\\') || raw.len() > 1024
    {
        return Err(INVALID.into());
    }
    let url = Url::parse(raw).map_err(|_| INVALID)?;
    if url.host().is_none()
        || url.fragment().is_some()
        || url.query().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || raw
            .split_once("://")
            .is_none_or(|(_, s)| s.split('/').next().unwrap_or_default().contains('@'))
    {
        return Err("地址中请勿包含账号、密码、查询参数或片段。".into());
    }
    Ok(url)
}

pub fn endpoint(input: &str) -> Result<String, String> {
    let url = base(input)?;
    let loopback = match url.host() {
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        _ => false,
    };
    if url.scheme() != "https" && !(url.scheme() == "http" && loopback) {
        return Err(INVALID.into());
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

fn share(input: &str) -> Result<String, String> {
    let url = base(input).map_err(|_| "共享路径应为 smb://主机/共享名，不含用户名或密码。")?;
    if url.scheme() != "smb" || url.port().is_some() || url.path().trim_matches('/').is_empty() {
        return Err("共享路径应为 smb://主机/共享名。".into());
    }
    Ok(url.as_str().to_owned())
}

pub fn service_link(input: &str) -> Option<String> {
    let url = base(input).ok()?;
    (url.scheme() == "https").then(|| url.to_string())
}

pub fn same_origin(endpoint: &str, href: &str) -> bool {
    let Ok(server) = Url::parse(endpoint) else {
        return false;
    };
    service_link(href)
        .and_then(|s| Url::parse(&s).ok())
        .is_some_and(|u| u.origin() == server.origin())
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub shares: Vec<String>,
    #[serde(default)]
    pub links: Vec<String>,
    #[serde(default)]
    pub portal: bool,
}

impl Profile {
    pub fn new(
        name: &str,
        address: &str,
        shares: &str,
        links: &str,
        portal: bool,
    ) -> Result<Self, String> {
        let url = endpoint(address)?;
        if portal && !url.starts_with("https://") {
            return Err("免令牌门户仅支持 HTTPS。".into());
        }
        let name = name.trim();
        let name = if name.is_empty() {
            Url::parse(&url).unwrap().host_str().unwrap().to_owned()
        } else {
            name.to_string()
        };
        if name.chars().count() > 64 || name.chars().any(char::is_control) {
            return Err("名称最多 64 个字符。".into());
        }
        fn entries(s: &str) -> impl Iterator<Item = &str> {
            s.split([',', '，', '\n'])
                .map(str::trim)
                .filter(|v| !v.is_empty())
        }
        let shares = entries(shares).map(share).collect::<Result<Vec<_>, _>>()?;
        let links = entries(links)
            .map(|s| service_link(s).ok_or("快捷链接仅支持不含账号和参数的 HTTPS 网址。"))
            .collect::<Result<Vec<_>, _>>()?;
        if shares.len() > 32 || links.len() > 32 {
            return Err("每台设备最多添加 32 个共享和 32 个快捷链接。".into());
        }
        Ok(Self {
            name,
            url,
            shares,
            links,
            portal,
        })
    }
}

#[derive(Clone)]
pub struct Remote {
    pub profile: Profile,
    pub token: Option<Arc<str>>,
}
impl Remote {
    pub fn new(profile: Profile, secret: &str) -> Result<Self, String> {
        let token = if profile.portal {
            if !secret.is_empty() {
                return Err("门户模式不会发送令牌，请清空令牌输入框。".into());
            }
            None
        } else {
            if !(24..=1024).contains(&secret.len()) || !secret.bytes().all(|b| b.is_ascii_graphic())
            {
                return Err("请输入 24 至 1024 个非空白 ASCII 字符的采集端令牌。".into());
            }
            Some(Arc::from(secret))
        };
        Ok(Self { profile, token })
    }
}

pub fn path() -> Result<PathBuf, String> {
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or(BAD_CONFIG)?;
    Ok(home.join("Library/Application Support/RBay/servers.json"))
}

pub fn load(p: &Path) -> Result<Vec<Profile>, String> {
    let raw = match fs::read(p) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(_) => return Err(BAD_CONFIG.into()),
        Ok(bytes) => bytes,
    };
    let profiles: Vec<Profile> = serde_json::from_slice(&raw).map_err(|_| BAD_CONFIG)?;
    let mut result = Vec::new();
    for s in profiles {
        let profile = Profile::new(
            &s.name,
            &s.url,
            &s.shares.join(","),
            &s.links.join(","),
            s.portal,
        )
        .map_err(|_| BAD_CONFIG)?;
        if result.iter().any(|v: &Profile| v.url == profile.url) {
            return Err(BAD_CONFIG.into());
        }
        result.push(profile);
    }
    Ok(result)
}

pub fn write(p: &Path, before: &[Profile], after: &[Profile]) -> Result<(), String> {
    if load(p)? != before {
        return Err("设备列表已被修改，请重新打开应用再试。".into());
    }
    let save = || -> io::Result<()> {
        let dir = p.parent().ok_or(io::ErrorKind::InvalidInput)?;
        if !dir.exists() {
            fs::create_dir_all(dir)?;
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
        }
        let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&tmp)?;
        let save = (|| {
            file.write_all(&serde_json::to_vec_pretty(after)?)?;
            file.sync_all()?;
            fs::rename(&tmp, p)
        })();
        if save.is_err() {
            let _ = fs::remove_file(tmp);
        }
        save
    };
    save().map_err(|_| "写入设备列表失败，请检查应用支持目录权限。".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_policy() {
        assert_eq!(
            endpoint("https://box.example.org/my/").unwrap(),
            "https://box.example.org/my"
        );
        assert!(endpoint(LOCAL).is_ok());
        assert!(endpoint("http://[::1]:8791").is_ok());
        for bad in [
            "http://box.example.org",
            "file:///private",
            "smb://nas/share",
            "https://a:b@host",
            "https://box.example.org/#a",
            "https://host?k=1",
            "https://box.example.org\\@other.example.org",
            "http://127.0.0.1.example.org",
        ] {
            assert!(endpoint(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn restrict_discovered_links_to_https_same_origin() {
        assert!(same_origin(
            "https://box.example.org",
            "https://box.example.org/app"
        ));
        for bad in [
            "https://box.example.org:8443",
            "https://box.example.org.other.com",
            "https://user@box.example.org",
            "file:///tmp",
            "javascript:alert(1)",
            "https://box.example.org/?auth=x",
        ] {
            assert!(!same_origin("https://box.example.org", bad));
        }
    }

    #[test]
    fn shares_and_credentials() {
        for bad in [
            "smb://alice@files.example.org/share",
            "smb://files.example.org",
            "https://files.example.org/path",
        ] {
            assert!(share(bad).is_err());
        }
        let p = Profile::new("Desk", LOCAL, "smb://files.example.org/Albums", "", false).unwrap();
        let key = "x".repeat(32);
        assert!(Remote::new(p.clone(), "").is_err());
        assert!(Remote::new(p.clone(), "bad\nheader").is_err());
        let r = Remote::new(p, &key).unwrap();
        assert!(!serde_json::to_string(&r.profile).unwrap().contains(&key));
        let portal = Profile::new("Box", "https://box.example.org", "", "", true).unwrap();
        assert!(Remote::new(portal.clone(), &key).is_err());
        assert!(Remote::new(portal, "").is_ok());
    }

    #[test]
    fn atomic_profile_storage_does_not_clobber_bad_data() {
        let path = Path::new("target")
            .join(format!("config-test-{}", std::process::id()))
            .join("servers.json");
        let profiles = vec![Profile::new("Box", LOCAL, "", "", false).unwrap()];
        write(&path, &[], &profiles).unwrap();
        assert_eq!(load(&path).unwrap(), profiles);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(write(&path, &[], &[]).is_err());
        fs::write(&path, b"bad").unwrap();
        assert!(write(&path, &[], &[]).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"bad");
        fs::remove_file(&path).unwrap();
        fs::remove_dir(path.parent().unwrap()).unwrap();
    }
}
