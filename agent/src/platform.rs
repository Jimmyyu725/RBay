//! OS-specific selection rules. The decisions are pure functions so they can
//! be tested on any host.

use std::collections::HashMap;
use std::path::Path;

/// Physical interfaces only: bridges, tunnels and container links repeat bytes
/// that already crossed a physical one.
#[cfg(target_os = "macos")]
pub fn is_counted_interface(name: &str) -> bool {
    is_macos_hardware_interface(name)
}

#[cfg(target_os = "linux")]
pub fn is_counted_interface(name: &str) -> bool {
    use std::sync::LazyLock;
    // Containers expose no hardware-backed interface at all; decide per call
    // because USB adapters can appear later.
    static NET: LazyLock<&Path> = LazyLock::new(|| Path::new("/sys/class/net"));
    let has_device = |name: &str| NET.join(name).join("device").exists();
    let any_hardware = std::fs::read_dir(*NET).is_ok_and(|entries| {
        entries.flatten().any(|e| e.file_name().to_str().is_some_and(has_device))
    });
    if any_hardware { has_device(name) } else { !is_linux_virtual_interface(name) }
}

#[cfg(any(target_os = "macos", test))]
fn is_macos_hardware_interface(name: &str) -> bool {
    name.strip_prefix("en").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(any(target_os = "linux", test))]
fn is_linux_virtual_interface(name: &str) -> bool {
    const PREFIXES: [&str; 13] = [
        "br-",
        "docker",
        "dummy",
        "ifb",
        "podman",
        "sit",
        "tailscale",
        "tap",
        "tun",
        "veth",
        "virbr",
        "wg",
        "zt",
    ];
    name == "lo" || PREFIXES.iter().any(|p| name.starts_with(p))
}

/// `/dev/disk3s1s1` -> `disk3`.
#[cfg(any(target_os = "macos", test))]
fn whole_disk(device: &str) -> Option<&str> {
    let name = device.strip_prefix("/dev/")?;
    let digits = name.strip_prefix("disk")?;
    let len = digits.bytes().take_while(u8::is_ascii_digit).count();
    (len > 0).then(|| &name[.."disk".len() + len])
}

/// How a mounted volume maps to storage.
pub struct VolumeKeys {
    /// Volumes with equal `space` share one pool and report the same usage.
    pub space: String,
    /// Volumes with equal `io` share one set of read/write counters.
    pub io: String,
}

#[cfg(target_os = "macos")]
pub fn volume_keys(_name: &str, file_system: &str, mount: &Path) -> Option<VolumeKeys> {
    let stat = rustix::fs::statfs(mount).ok()?;
    let device: Vec<u8> =
        stat.f_mntfromname.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
    let device = String::from_utf8(device).ok()?;
    let io = whole_disk(&device)?.to_owned();
    // All volumes of an APFS container draw from the same free space.
    let space = if file_system == "apfs" { io.clone() } else { device };
    Some(VolumeKeys { space, io })
}

#[cfg(target_os = "linux")]
pub fn volume_keys(name: &str, _file_system: &str, _mount: &Path) -> Option<VolumeKeys> {
    Some(VolumeKeys { space: name.to_owned(), io: name.to_owned() })
}

/// Network, layered and in-memory file systems. Network mounts can block
/// forever when the server is gone; the others are not disks.
pub fn is_local_disk_file_system(name: &str) -> bool {
    const SKIPPED: [&str; 16] = [
        "9p", "afpfs", "autofs", "ceph", "cifs", "devfs", "efivarfs", "nfs", "nfs4", "overlay",
        "ramfs", "smb3", "smbfs", "squashfs", "tmpfs", "webdav",
    ];
    !SKIPPED.contains(&name) && !name.starts_with("fuse.")
}

/// Cumulative (read, written) bytes per physical disk.
#[cfg(target_os = "macos")]
pub fn disk_counters(disks: &mut [(String, sysinfo::Disk)]) -> HashMap<String, [u64; 2]> {
    let kind = sysinfo::DiskRefreshKind::nothing().with_io_usage();
    disks
        .iter_mut()
        .map(|(key, disk)| {
            disk.refresh_specifics(kind);
            let usage = disk.usage();
            (key.clone(), [usage.total_read_bytes, usage.total_written_bytes])
        })
        .collect()
}

#[cfg(target_os = "linux")]
pub fn disk_counters(_disks: &mut [(String, sysinfo::Disk)]) -> HashMap<String, [u64; 2]> {
    let text = std::fs::read_to_string("/proc/diskstats").unwrap_or_default();
    parse_diskstats(&text, |name| {
        // Partitions, md, dm, loop and zram have no `device` link here.
        Path::new("/sys/block").join(name).join("device").exists()
    })
}

#[cfg(any(target_os = "linux", test))]
fn parse_diskstats(text: &str, is_physical: impl Fn(&str) -> bool) -> HashMap<String, [u64; 2]> {
    // The kernel always reports 512-byte sectors here.
    const SECTOR: u64 = 512;
    text.lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_ascii_whitespace().collect();
            let name = *fields.get(2)?;
            let read: u64 = fields.get(5)?.parse().ok()?;
            let written: u64 = fields.get(9)?.parse().ok()?;
            is_physical(name).then(|| {
                (name.to_owned(), [read.saturating_mul(SECTOR), written.saturating_mul(SECTOR)])
            })
        })
        .collect()
}

/// Current ZFS ARC size in bytes; zero without ZFS.
#[cfg(target_os = "linux")]
pub fn arc_bytes() -> u64 {
    std::fs::read_to_string("/proc/spl/kstat/zfs/arcstats")
        .ok()
        .and_then(|text| parse_arcstats(&text))
        .unwrap_or(0)
}

#[cfg(target_os = "macos")]
pub fn arc_bytes() -> u64 {
    0
}

#[cfg(any(target_os = "linux", test))]
fn parse_arcstats(text: &str) -> Option<u64> {
    text.lines().find_map(|line| {
        let mut fields = line.split_ascii_whitespace();
        (fields.next()? == "size").then(|| fields.nth(1)?.parse().ok())?
    })
}

#[derive(Debug, Default, PartialEq)]
pub struct Temperatures {
    pub cpu: Option<f64>,
    pub nvme: Option<f64>,
}

/// Picks the hottest CPU sensor and the hottest internal SSD sensor. Sensors
/// that are not clearly one of the two are ignored rather than guessed.
pub fn pick_temperatures<'a>(
    readings: impl Iterator<Item = (&'a str, Option<f32>)>,
) -> Temperatures {
    const CPU: [&str; 11] = [
        // Linux hwmon chips
        "coretemp",
        "k10temp",
        "zenpower",
        "cpu_thermal",
        "cpu-thermal",
        "soc_thermal",
        // Apple silicon dies and clusters, Intel Macs
        "PMU tdie",
        "pACC MTR Temp",
        "eACC MTR Temp",
        "PECI CPU",
        "CPU Proximity",
    ];
    const SSD: [&str; 2] = ["nvme", "NAND"];

    let mut out = Temperatures::default();
    for (label, value) in readings {
        let Some(value) = value.map(f64::from).filter(|v| *v > 0.0 && *v < 150.0) else {
            continue;
        };
        let slot = if CPU.iter().any(|p| label.starts_with(p)) {
            &mut out.cpu
        } else if SSD.iter().any(|p| label.starts_with(p)) {
            &mut out.nvme
        } else {
            continue;
        };
        let value = crate::counters::round1(value);
        *slot = Some(slot.map_or(value, |old| old.max(value)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interface_rules() {
        assert!(is_macos_hardware_interface("en0"));
        assert!(is_macos_hardware_interface("en12"));
        for name in ["lo0", "utun3", "bridge0", "awdl0", "en", "enx"] {
            assert!(!is_macos_hardware_interface(name));
        }
        for name in ["lo", "docker0", "br-12ab", "veth9", "wg0", "tailscale0"] {
            assert!(is_linux_virtual_interface(name));
        }
        assert!(!is_linux_virtual_interface("eth0"));
        assert!(!is_linux_virtual_interface("enp3s0"));
    }

    #[test]
    fn whole_disk_names() {
        assert_eq!(whole_disk("/dev/disk3s1s1"), Some("disk3"));
        assert_eq!(whole_disk("/dev/disk12"), Some("disk12"));
        assert_eq!(whole_disk("//server/share"), None);
        assert_eq!(whole_disk("/dev/disk"), None);
    }

    #[test]
    fn diskstats_counts_whole_disks_once() {
        let text = "\
   8       0 sda 10 0 100 5 20 0 200 7 0 9 12
   8       1 sda1 9 0 90 5 19 0 190 7 0 9 12
 253       0 dm-0 9 0 90 5 19 0 190 7 0 9 12
broken line";
        let counters = parse_diskstats(text, |name| name == "sda");
        assert_eq!(counters, HashMap::from([("sda".to_owned(), [51_200, 102_400])]));
    }

    #[test]
    fn arcstats_size() {
        let text = "13 1 0x01 123 33456 1 2\nname type data\nhits 4 9\nsize 4 4096\nc 4 1";
        assert_eq!(parse_arcstats(text), Some(4096));
        assert_eq!(parse_arcstats("name type data\n"), None);
    }

    #[test]
    fn temperatures_ignore_unknown_and_invalid_sensors() {
        let readings = [
            ("acpitz temp1", Some(99.0)),
            ("gas gauge battery", Some(34.0)),
            ("coretemp Core 0", Some(51.04)),
            ("coretemp Package id 0", Some(55.06)),
            ("coretemp Core 1", Some(0.0)),
            ("nvme Composite", Some(f32::NAN)),
        ];
        assert_eq!(
            pick_temperatures(readings.into_iter()),
            Temperatures { cpu: Some(55.1), nvme: None }
        );
        assert_eq!(pick_temperatures([].into_iter()), Temperatures::default());
    }

    #[test]
    fn network_file_systems_are_skipped() {
        for name in ["nfs4", "smbfs", "fuse.sshfs", "overlay", "tmpfs"] {
            assert!(!is_local_disk_file_system(name));
        }
        for name in ["apfs", "ext4", "zfs", "btrfs", "exfat", "fuseblk"] {
            assert!(is_local_disk_file_system(name));
        }
    }
}
