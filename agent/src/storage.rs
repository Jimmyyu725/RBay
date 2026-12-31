//! Disk space, refreshed once a minute on its own thread because a failing
//! mount can block, and that must not stall live metrics.

use std::collections::HashSet;
use std::path::Path;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use sysinfo::{Disk, DiskRefreshKind, Disks};

use crate::platform;
use crate::sampler::unix_now;

const INTERVAL: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Default, Serialize)]
pub struct Space {
    pub total: u64,
    pub used: u64,
    pub available: u64,
}

#[derive(Clone, Serialize)]
pub struct Item {
    label: String,
    bytes: u64,
}

#[derive(Clone, Serialize)]
pub struct Volume {
    mount: String,
    filesystem: String,
    #[serde(flatten)]
    space: Space,
}

#[derive(Clone, Serialize)]
pub struct Storage {
    // Keep the original storage.json schema for older clients.
    #[serde(skip)]
    pub volumes: Vec<Volume>,
    pub checked: u64,
    pub root: Space,
    /// Always null: volumes can overlap, so a cross-disk sum would be wrong.
    total: Option<u64>,
    used: Option<u64>,
    items: Vec<Item>,
}

/// Disks paired with the key of the physical device behind them.
pub type DiskSet = Vec<(String, Disk)>;

pub fn root_only() -> Storage {
    Storage {
        checked: unix_now() as u64,
        root: space(Path::new("/")).unwrap_or_default(),
        total: None,
        used: None,
        items: Vec::new(),
        volumes: Vec::new(),
    }
}

pub fn spawn(shared: Arc<Mutex<Storage>>, disks: Sender<DiskSet>) -> Result<(), String> {
    std::thread::Builder::new()
        .name("storage".into())
        .spawn(move || {
            loop {
                let (storage, set) = collect();
                *shared.lock().unwrap() = storage;
                if disks.send(set).is_err() {
                    return;
                }
                std::thread::sleep(INTERVAL);
            }
        })
        .map(drop)
        .map_err(|e| format!("cannot start storage thread: {e}"))
}

fn collect() -> (Storage, DiskSet) {
    let mut storage = root_only();
    let mut set = DiskSet::new();
    let Ok(disks) = Disks::new_with_refreshed_list_specifics(DiskRefreshKind::nothing()) else {
        return (storage, set);
    };
    let mut disks: Vec<Disk> = disks.into();
    // Shortest path first, so `/` represents its pool rather than a bind mount.
    disks.sort_by_key(|d| (d.mount_point().as_os_str().len(), d.mount_point().to_owned()));

    let mut seen_space = HashSet::new();
    let mut seen_io = HashSet::new();
    for disk in disks {
        let file_system = disk.file_system().to_string_lossy();
        if !platform::is_local_disk_file_system(&file_system) {
            continue;
        }
        let name = disk.name().to_string_lossy();
        let Some(keys) = platform::volume_keys(&name, &file_system, disk.mount_point()) else {
            continue;
        };
        if seen_space.insert(keys.space)
            && let Some(space) = space(disk.mount_point())
        {
            storage.volumes.push(Volume {
                mount: disk.mount_point().to_string_lossy().into_owned(),
                filesystem: file_system.to_string(),
                space,
            });
            storage.items.push(Item {
                label: disk.mount_point().to_string_lossy().into_owned(),
                bytes: space.used,
            });
        }
        if seen_io.insert(keys.io.clone()) {
            set.push((keys.io, disk));
        }
    }
    (storage, set)
}

/// `used + available` can be lower than `total`: file systems may reserve
/// blocks that ordinary users cannot fill.
fn space(path: &Path) -> Option<Space> {
    let stat = rustix::fs::statvfs(path).ok()?;
    from_stat(stat)
}

pub fn from_stat(stat: rustix::fs::StatVfs) -> Option<Space> {
    (stat.f_blocks > 0).then(|| Space {
        total: stat.f_blocks.saturating_mul(stat.f_frsize),
        used: stat.f_blocks.saturating_sub(stat.f_bfree).saturating_mul(stat.f_frsize),
        available: stat.f_bavail.saturating_mul(stat.f_frsize),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_real_volumes_without_cross_disk_sum() {
        let (storage, _) = collect();
        assert!(storage.root.total > 0);
        assert!(storage.root.used + storage.root.available <= storage.root.total);
        let labels: HashSet<_> = storage.items.iter().map(|i| &i.label).collect();
        assert_eq!(labels.len(), storage.items.len());
        let json = serde_json::to_value(&storage).unwrap();
        assert!(json["total"].is_null() && json["used"].is_null());
    }
}
