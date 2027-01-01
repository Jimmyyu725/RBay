//! Generate data-only fragments for manual review, never shell commands.
use super::{Access, BTreeMap, Failure, FsResult, Pool, Protocol, Rule, Value, identifier, json};
use std::fmt::Write as _;
use std::net::Ipv4Addr;
use std::path::Path;

pub(super) fn valid_subject(protocol: Protocol, value: &str) -> bool {
    match protocol {
        Protocol::Smb => identifier(value) && !matches!(value, "root" | "nobody" | "guest"),
        Protocol::Nfs => value.parse::<Ipv4Addr>().is_ok_and(|ip| {
            (ip.is_private() || ip.is_loopback()) && !matches!(ip.octets()[3], 0 | 255)
        }),
    }
}
pub(super) fn valid_folder(value: &str) -> bool {
    !value.starts_with('.') && !value.contains('/') && !value.is_empty() && value.trim() == value
}
pub(super) fn valid_path(path: &Path) -> bool {
    path.to_str().is_some_and(|s| {
        s.len() <= 768 && s.chars().all(|c| c.is_alphanumeric() || "/.-_ ".contains(c))
    })
}

pub(super) fn render(pools: &BTreeMap<String, Pool>, rules: &[Rule]) -> FsResult<Value> {
    let mut smb = String::new();
    let mut nfs = String::new();
    for (id, pool) in pools {
        let Some(shared) = pool.shared.as_deref() else { continue };
        pool.check()?;
        let path = pool.root.join(shared);
        if !valid_path(&path) {
            return Err(Failure::Forbidden);
        }
        let raw = path.to_str().ok_or(Failure::Invalid)?;
        let mut users = Vec::new();
        let mut writers = Vec::new();
        let mut hosts = Vec::new();
        for r in rules.iter().filter(|r| r.pool == *id) {
            // A global or pool-level read-only switch always takes priority.
            let write = pool.workspace.writable && r.access == Access::Write;
            match r.protocol {
                Protocol::Smb => {
                    users.push(r.subject.as_str());
                    if write {
                        writers.push(r.subject.as_str());
                    }
                }
                Protocol::Nfs => {
                    let mode = if write { "rw" } else { "ro" };
                    hosts.push(format!("{}({mode},sync,secure,subtree_check,root_squash,all_squash,anonuid=65534,anongid=65534)",r.subject));
                }
            }
        }
        if !users.is_empty() {
            users.sort_unstable();
            writers.sort_unstable();
            writeln!(smb,"[rbay-{id}]\n    path = {raw}\n    guest ok = no\n    read only = yes\n    valid users = {}\n    write list = {}\n    admin users =\n    follow symlinks = no\n    wide links = no\n    inherit permissions = no\n    create mask = 0660\n    directory mask = 0770\n",users.join(" "),writers.join(" ")).unwrap();
        }
        if !hosts.is_empty() {
            hosts.sort_unstable();
            let entry = format!("{} {}", raw.replace(' ', "\\040"), hosts.join(" "));
            if entry.len() > 3500 {
                return Err(Failure::TooLarge);
            }
            writeln!(nfs, "{entry}").unwrap();
        }
    }
    Ok(json!({"smb":smb,"nfs":nfs}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_expansions_and_open_exports() {
        for s in ["root", "@users", "+group", "a b", "jane\nread only=no", "a%U", "guest", "bad=1"]
        {
            assert!(!valid_subject(Protocol::Smb, s));
        }
        for s in ["*", "0.0.0.0", "192.168.1.0/24", "10.0.0.4(rw)", "1.1.1.1", "192.168.1.255"] {
            assert!(!valid_subject(Protocol::Nfs, s));
        }
        assert!(valid_subject(Protocol::Nfs, "10.1.2.3"));
        assert!(valid_subject(Protocol::Smb, "reader_a"));
        for s in ["/tmp/%S", "/tmp/a\n[global]", "/tmp/'quoted'", "/tmp/test#x", "/tmp/path\\"] {
            assert!(!valid_path(Path::new(s)));
        }
        for s in ["../a", "/root", "x/y", ".rbay", " name"] {
            assert!(!valid_folder(s));
        }
    }
}
