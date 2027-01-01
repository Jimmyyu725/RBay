//! An operator selects existing storage roots at startup. HTTP can never add
//! a host path, grant system access, or directly reload a network service.
mod exports;
use crate::library::{self, Failure, Result as FsResult, Workspace};
use rustix::fs::{self, AtFlags};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use subtle::ConstantTimeEq;

const STATE: &str = "access.json";
const MAX_CONFIG: usize = 256 * 1024;
const MAX_USERS: usize = 64;
const MAX_RULES: usize = 128;
const MAX_POOLS: usize = 16;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    id: String,
    name: String,
    path: PathBuf,
    #[serde(default)]
    writable: bool,
    shared: Option<String>,
    #[serde(default)]
    mount: bool,
}

pub struct Pool {
    name: String,
    root: PathBuf,
    shared: Option<String>,
    filesystem: String,
    mount: bool,
    pub workspace: Arc<Workspace>,
}

pub struct Site {
    directory: File,
    pub pools: BTreeMap<String, Pool>,
    rules: RwLock<Arc<Rules>>,
    // Only writers wait on disk I/O. Authentication snapshots never do.
    writer: Mutex<()>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    None,
    Read,
    Write,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Smb,
    Nfs,
}

type Grants = BTreeMap<String, Access>;
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Member {
    digest: String,
    grants: Grants,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    pool: String,
    protocol: Protocol,
    subject: String,
    access: Access,
}
#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Rules {
    revision: u64,
    bindings: BTreeMap<String, String>,
    members: BTreeMap<String, Member>,
    shares: Vec<Rule>,
}

#[derive(Clone)]
pub enum Identity {
    Owner,
    Member { name: String, grants: Grants },
}
impl Identity {
    pub fn owner(&self) -> bool {
        matches!(self, Self::Owner)
    }
    pub fn access(&self, id: &str) -> Access {
        match self {
            Self::Owner => Access::Write,
            Self::Member { grants, .. } => grants.get(id).copied().unwrap_or(Access::None),
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
pub enum Edit {
    Invite { name: String, pool: String, access: Access },
    Grant { name: String, pool: String, access: Access },
    Revoke { name: String },
    Share { pool: String, protocol: Protocol, subject: String, access: Access },
}

fn identifier(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-'))
}
fn digest(data: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(64);
    for byte in Sha256::digest(data) {
        write!(out, "{byte:02x}").unwrap();
    }
    out
}
fn load<T: DeserializeOwned>(dir: &File, file: &str) -> FsResult<T> {
    let mut bytes = Vec::new();
    library::regular(dir, file)?.take(MAX_CONFIG as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_CONFIG {
        return Err(Failure::TooLarge);
    }
    serde_json::from_slice(&bytes).map_err(|_| Failure::Invalid)
}
fn overlap(a: &Path, b: &Path) -> std::io::Result<bool> {
    // Also catch case aliases and alternate names for the same directory.
    let stat = a.metadata()?;
    for path in b.ancestors() {
        let other = path.metadata()?;
        if (stat.dev(), stat.ino()) == (other.dev(), other.ino()) {
            return Ok(true);
        }
    }
    Ok(false)
}
fn mounted(path: &Path) -> bool {
    #[cfg(target_os = "linux")]
    {
        let encoded = path
            .to_string_lossy()
            .replace('\\', "\\134")
            .replace(' ', "\\040")
            .replace('\t', "\\011")
            .replace('\n', "\\012");
        std::fs::read_to_string("/proc/self/mountinfo").is_ok_and(|s| {
            s.lines().any(|line| line.split_ascii_whitespace().nth(4) == Some(encoded.as_str()))
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        path.parent()
            .and_then(|p| Some(p.metadata().ok()?.dev() != path.metadata().ok()?.dev()))
            .unwrap_or(false)
    }
}
impl Pool {
    fn check(&self) -> FsResult<()> {
        if self.root.canonicalize()? != self.root || self.mount && !mounted(&self.root) {
            return Err(Failure::Forbidden);
        }
        self.workspace.matches(&self.root, self.shared.as_deref())
    }
    fn binding(&self) -> FsResult<String> {
        self.check()?;
        let id = self.root.metadata()?.ino();
        let shared_id = self
            .shared
            .as_ref()
            .map(|n| self.root.join(n).metadata().map(|m| m.ino()))
            .transpose()?;
        let input = serde_json::to_vec(&(&self.root, id, &self.shared, shared_id))
            .map_err(|_| Failure::Invalid)?;
        Ok(digest(&input))
    }
}

impl Site {
    pub fn open(path: &Path, writes: bool) -> Result<Self, &'static str> {
        if !path.is_absolute() || path.is_symlink() {
            return Err("expected an absolute, private site directory");
        }
        let path = path.canonicalize().map_err(|_| "site unavailable")?;
        let parent = path.parent().ok_or("invalid site")?;
        let directory = File::open(&path).map_err(|_| "cannot open site")?;
        let meta = directory.metadata().map_err(|_| "cannot inspect site")?;
        if !meta.is_dir() || meta.mode() & 0o077 != 0 {
            return Err("site directory must be private (0700)");
        }
        directory.try_lock().map_err(|_| "site is in use or cannot be locked")?;
        let definitions: Vec<Definition> =
            load(&directory, "pools.json").map_err(|_| "invalid pools.json")?;
        if !(1..=MAX_POOLS).contains(&definitions.len()) {
            return Err("expected 1 to 16 pools");
        }
        let mut pools = BTreeMap::new();
        let mut paths = vec![path.clone()];
        // The file-system label is informational; access never relies on a label.
        let disks =
            sysinfo::Disks::new_with_refreshed_list_specifics(sysinfo::DiskRefreshKind::nothing())
                .ok();
        for d in definitions {
            if !identifier(&d.id)
                || pools.contains_key(&d.id)
                || d.name.trim().is_empty()
                || d.name.len() > 96
                || d.name.chars().any(char::is_control)
            {
                return Err("invalid or duplicate pool");
            }
            let raw = if d.path.is_absolute() {
                d.path
            } else if d.path.to_str().is_some_and(identifier) {
                parent.join(d.path)
            } else {
                return Err("expected absolute pool path or sibling name");
            };
            let raw: PathBuf = raw.components().collect();
            let root = raw.canonicalize().map_err(|_| "unknown pool root")?;
            if raw.is_symlink()
                || root.parent().is_none()
                || root.to_str().is_none()
                || paths
                    .iter()
                    .any(|p| overlap(p, &root).unwrap_or(true) || overlap(&root, p).unwrap_or(true))
            {
                return Err("overlapping, linked or invalid pool root");
            }
            let is_mount = mounted(&root);
            if d.mount && !is_mount {
                return Err("required pool mount unavailable");
            }
            let mut ws =
                Workspace::open(&root, writes && d.writable).map_err(|_| "cannot open pool")?;
            if let Some(folder) = &d.shared {
                if !exports::valid_path(&root.join(folder)) || !exports::valid_folder(folder) {
                    return Err("invalid export directory");
                }
                ws.pin_export(folder)
                    .map_err(|_| "shared directory must be an existing local child")?;
            }
            let filesystem = disks
                .as_ref()
                .and_then(|d| {
                    d.iter()
                        .filter(|disk| root.starts_with(disk.mount_point()))
                        .max_by_key(|disk| disk.mount_point().as_os_str().len())
                })
                .map(|disk| disk.file_system().to_string_lossy().into_owned())
                .unwrap_or_default();
            paths.push(root.clone());
            pools.insert(
                d.id,
                Pool {
                    name: d.name,
                    root,
                    shared: d.shared,
                    filesystem,
                    mount: is_mount,
                    workspace: Arc::new(ws),
                },
            );
        }
        let rules = match load(&directory, STATE) {
            Ok(r) => r,
            Err(Failure::Missing) => Rules::default(),
            Err(_) => return Err("invalid access.json"),
        };
        let site =
            Self { directory, pools, rules: RwLock::new(Arc::new(rules)), writer: Mutex::new(()) };
        let snapshot = site.snapshot();
        if site.validate(&snapshot).map_err(|_| "invalid access rules")? != snapshot.bindings {
            return Err("pool binding changed; review access rules before reassigning a pool");
        }
        Ok(site)
    }
    fn snapshot(&self) -> Arc<Rules> {
        self.rules.read().unwrap().clone()
    }
    pub fn authenticate(&self, token: &[u8]) -> Option<Identity> {
        if token.len() != 67 || !token.starts_with(b"rb_") {
            return None;
        }
        let candidate = digest(token);
        let rules = self.snapshot();
        let mut found = None;
        for (name, m) in &rules.members {
            if bool::from(m.digest.as_bytes().ct_eq(candidate.as_bytes())) {
                found = Some(Identity::Member { name: name.clone(), grants: m.grants.clone() });
            }
        }
        found
    }
    pub fn session(&self, identity: &Identity) -> FsResult<Value> {
        let name = match identity {
            Identity::Owner => "admin",
            Identity::Member { name, .. } => name,
        };
        let mut pools = Vec::new();
        for (id, pool) in &self.pools {
            let access = identity.access(id);
            if access == Access::None {
                continue;
            }
            let mut summary = pool.workspace.summary()?;
            summary.writable &= access == Access::Write;
            let mut item = json!({"id":id,"name":pool.name,"workspace":summary});
            if identity.owner() {
                item["shared"] = json!(pool.shared);
                item["filesystem"] = json!(pool.filesystem);
                item["mount"] = json!(pool.mount);
            }
            pools.push(item);
        }
        Ok(
            json!({"version":env!("CARGO_PKG_VERSION"),"site":true,"admin":identity.owner(),"name":name,"pools":pools}),
        )
    }
    fn validate(&self, rules: &Rules) -> FsResult<BTreeMap<String, String>> {
        if rules.members.len() > MAX_USERS || rules.shares.len() > MAX_RULES {
            return Err(Failure::TooLarge);
        }
        let mut subjects = BTreeSet::new();
        let mut digests = BTreeSet::new();
        let mut ids = BTreeSet::new();
        for (name, m) in &rules.members {
            if !identifier(name)
                || matches!(name.as_str(), "admin" | "root")
                || m.digest.len() != 64
                || !m.digest.bytes().all(|c| c.is_ascii_hexdigit())
                || !digests.insert(&m.digest)
            {
                return Err(Failure::Invalid);
            }
            for (id, access) in &m.grants {
                if *access == Access::None {
                    return Err(Failure::Invalid);
                }
                ids.insert(id);
            }
        }
        for r in &rules.shares {
            if r.access == Access::None
                || !exports::valid_subject(r.protocol, &r.subject)
                || !subjects.insert((&r.pool, r.protocol, &r.subject))
                || self.pools.get(&r.pool).is_none_or(|p| p.shared.is_none())
            {
                return Err(Failure::Invalid);
            }
            ids.insert(&r.pool);
        }
        ids.into_iter()
            .map(|id| Ok((id.clone(), self.pools.get(id).ok_or(Failure::Invalid)?.binding()?)))
            .collect()
    }
    fn allowed(&self, id: &str, access: Access) -> FsResult<()> {
        let p = self.pools.get(id).ok_or(Failure::Invalid)?;
        if access == Access::Write && !p.workspace.writable {
            return Err(Failure::Forbidden);
        }
        Ok(())
    }
    pub fn edit(&self, revision: u64, operation: Edit) -> FsResult<Value> {
        let _lock = self.writer.lock().unwrap();
        let mut next = (*self.snapshot()).clone();
        if revision != next.revision {
            return Err(Failure::Stale);
        }
        let mut token = None;
        match operation {
            Edit::Invite { name, pool, access } => {
                self.allowed(&pool, access)?;
                if access == Access::None {
                    return Err(Failure::Invalid);
                }
                if next.members.contains_key(&name) {
                    return Err(Failure::Conflict);
                }
                let generated = format!("rb_{}{}", library::unique()?, library::unique()?);
                next.members.insert(
                    name,
                    Member {
                        digest: digest(generated.as_bytes()),
                        grants: BTreeMap::from([(pool, access)]),
                    },
                );
                token = Some(generated);
            }
            Edit::Grant { name, pool, access } => {
                self.allowed(&pool, access)?;
                let m = next.members.get_mut(&name).ok_or(Failure::Missing)?;
                if access == Access::None {
                    m.grants.remove(&pool);
                } else {
                    m.grants.insert(pool, access);
                }
            }
            Edit::Revoke { name } => {
                next.members.remove(&name).ok_or(Failure::Missing)?;
            }
            Edit::Share { pool, protocol, subject, access } => {
                self.allowed(&pool, access)?;
                if !exports::valid_subject(protocol, &subject) {
                    return Err(Failure::Invalid);
                }
                let len = next.shares.len();
                next.shares
                    .retain(|r| r.pool != pool || r.protocol != protocol || r.subject != subject);
                if access != Access::None {
                    next.shares.push(Rule { pool, protocol, subject, access });
                } else if len == next.shares.len() {
                    return Err(Failure::Missing);
                }
            }
        }
        next.bindings = self.validate(&next)?;
        exports::render(&self.pools, &next.shares)?;
        next.revision = revision.checked_add(1).ok_or(Failure::Invalid)?;
        let data = serde_json::to_vec_pretty(&next).map_err(|_| Failure::Invalid)?;
        if data.len() > MAX_CONFIG {
            return Err(Failure::TooLarge);
        }
        let tmp = format!(".access-{}.tmp", library::unique()?);
        let mut f = library::new_file(&self.directory, &tmp)?;
        let result = (|| -> FsResult<()> {
            f.write_all(&data)?;
            f.sync_all()?;
            fs::renameat(&self.directory, tmp.as_str(), &self.directory, STATE)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::unlinkat(&self.directory, tmp.as_str(), AtFlags::empty());
            result?;
        }
        let revision = next.revision;
        *self.rules.write().unwrap() = Arc::new(next);
        self.directory.sync_all()?;
        Ok(json!({"revision":revision,"token":token}))
    }
    pub fn admin(&self) -> FsResult<Value> {
        let rules = self.snapshot();
        let members: Vec<_> =
            rules.members.iter().map(|(name, m)| json!({"name":name,"grants":m.grants})).collect();
        let preview = exports::render(&self.pools, &rules.shares)?;
        Ok(
            json!({"revision":rules.revision,"members":members,"shares":rules.shares,"preview":preview}),
        )
    }
}
