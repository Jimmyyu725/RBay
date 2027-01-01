//! An opt-in workspace. All file operations are relative to a pinned directory.
//! No URL or directory entry is ever joined onto a host path for access.
use rustix::fs::{self, AtFlags, FileType, Mode, OFlags, RenameFlags};
use rustix::io::Errno;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::storage::{self, Space};

pub const MIB: u64 = 1024 * 1024;
pub const MAX_UPLOAD: u64 = 1024 * MIB;
const MAX_ENTRIES: usize = 10_000;
const PRIVATE: &str = ".rbay";
const SETTINGS: &str = "policy.json";

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    Missing,
    Invalid,
    Forbidden,
    Conflict,
    NoSpace,
    TooLarge,
    Busy,
    Stale,
    Io,
}
pub type Result<T> = std::result::Result<T, Failure>;

impl From<Errno> for Failure {
    fn from(e: Errno) -> Self {
        match e {
            Errno::NOENT => Self::Missing,
            Errno::EXIST | Errno::NOTEMPTY => Self::Conflict,
            Errno::NOSPC | Errno::DQUOT => Self::NoSpace,
            Errno::INVAL | Errno::NAMETOOLONG => Self::Invalid,
            Errno::ACCESS
            | Errno::PERM
            | Errno::LOOP
            | Errno::NOTDIR
            | Errno::XDEV
            | Errno::ROFS => Self::Forbidden,
            _ => Self::Io,
        }
    }
}
impl From<std::io::Error> for Failure {
    fn from(e: std::io::Error) -> Self {
        e.raw_os_error().map(Errno::from_raw_os_error).map(Self::from).unwrap_or(Self::Io)
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Policy {
    pub warn_percent: u8,
    pub reserve_mib: u64,
}
impl Default for Policy {
    fn default() -> Self {
        Self { warn_percent: 85, reserve_mib: 64 }
    }
}
impl Policy {
    fn validate(self) -> Result<Self> {
        if !(1..=99).contains(&self.warn_percent) || self.reserve_mib > 1 << 30 {
            Err(Failure::Invalid)
        } else {
            Ok(self)
        }
    }
    fn permits(self, available: u64, length: u64) -> bool {
        available.checked_sub(length).is_some_and(|n| n >= self.reserve_mib * MIB)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    #[serde(flatten)]
    pub space: Space,
    pub writable: bool,
    pub policy: Policy,
    pub warning: bool,
    pub max_upload: u64,
}

#[derive(Serialize, Debug)]
pub struct Entry {
    pub name: String,
    pub directory: bool,
    pub bytes: u64,
    pub modified: i64,
}
#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Recycled {
    pub id: String,
    pub path: String,
    pub time: u64,
}

fn component(name: &str) -> Result<()> {
    if name.is_empty()
        || name.len() > 255
        || name.starts_with('.')
        || name.contains(['/', '\\'])
        || name.chars().any(char::is_control)
    {
        return Err(Failure::Invalid);
    }
    Ok(())
}

fn check_path(path: &str) -> Result<()> {
    if path.len() > 4096 || path.split('/').count() > 64 {
        return Err(Failure::Invalid);
    }
    if !path.is_empty() {
        for name in path.split('/') {
            component(name)?;
        }
    }
    Ok(())
}

pub(crate) fn unique() -> Result<String> {
    let mut data = [0u8; 16];
    getrandom::fill(&mut data).map_err(|_| Failure::Io)?;
    Ok(format!("{:032x}", u128::from_le_bytes(data)))
}

fn folder(parent: &File, name: &str) -> Result<File> {
    let handle = File::from(fs::openat(
        parent,
        name,
        OFlags::CLOEXEC | OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::DIRECTORY,
        Mode::empty(),
    )?);
    if fs::fstat(&handle)?.st_dev != fs::fstat(parent)?.st_dev {
        return Err(Failure::Forbidden);
    }
    Ok(handle)
}

fn create_private(parent: &File, name: &str) -> Result<File> {
    match fs::mkdirat(parent, name, Mode::from_raw_mode(0o700)) {
        Ok(()) | Err(Errno::EXIST) => folder(parent, name),
        Err(e) => Err(e.into()),
    }
}

fn metadata(parent: &File, name: &str) -> Result<Entry> {
    let st = fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW)?;
    if st.st_dev != fs::fstat(parent)?.st_dev {
        return Err(Failure::Forbidden);
    }
    let directory = match FileType::from_raw_mode(st.st_mode) {
        FileType::Directory => true,
        FileType::RegularFile if st.st_nlink == 1 => false,
        _ => return Err(Failure::Forbidden),
    };
    Ok(Entry {
        name: name.to_owned(),
        directory,
        bytes: if directory { 0 } else { st.st_size.max(0) as u64 },
        modified: st.st_mtime,
    })
}

pub(crate) fn regular(parent: &File, name: &str) -> Result<File> {
    if metadata(parent, name)?.directory {
        return Err(Failure::Invalid);
    }
    let file = File::from(fs::openat(
        parent,
        name,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
        Mode::empty(),
    )?);
    let st = fs::fstat(&file)?;
    if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile
        || st.st_nlink != 1
        || st.st_dev != fs::fstat(parent)?.st_dev
    {
        return Err(Failure::Forbidden);
    }
    Ok(file)
}

fn read_small<T: serde::de::DeserializeOwned>(parent: &File, name: &str) -> Result<T> {
    let mut data = Vec::new();
    regular(parent, name)?.take(32 * 1024 + 1).read_to_end(&mut data)?;
    if data.len() > 32 * 1024 {
        return Err(Failure::TooLarge);
    }
    serde_json::from_slice(&data).map_err(|_| Failure::Invalid)
}

fn each_name(dir: &File, mut f: impl FnMut(&str) -> Result<()>) -> Result<()> {
    for (count, item) in fs::Dir::read_from(dir)?.enumerate() {
        if count >= MAX_ENTRIES + 2 {
            return Err(Failure::TooLarge);
        }
        let item = item?;
        let Ok(name) = item.file_name().to_str() else { continue };
        if component(name).is_ok() {
            f(name)?;
        }
    }
    Ok(())
}

fn move_new(parent: &File, from: &str, out: &File, to: &str) -> Result<()> {
    fs::renameat_with(parent, from, out, to, RenameFlags::NOREPLACE)?;
    Ok(())
}

pub struct Workspace {
    root: File,
    pub(crate) writable: bool,
    exported: Option<File>,
    policy: Mutex<Policy>,
    // One mutation at a time, including uploads and policy updates.
    writer: Arc<Semaphore>,
}
impl Workspace {
    pub fn open(path: &Path, writable: bool) -> Result<Self> {
        // Remove trailing slashes before NOFOLLOW: a trailing slash otherwise
        // makes a final symlink an intermediate path component on Unix.
        if !path.is_absolute() || path.file_name().is_none() {
            return Err(Failure::Invalid);
        }
        let path = path.components().collect::<std::path::PathBuf>();
        if path.is_symlink() {
            return Err(Failure::Invalid);
        }
        let root = File::from(fs::open(
            path,
            OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::RDONLY | OFlags::CLOEXEC,
            Mode::empty(),
        )?);
        let st = fs::fstat(&root)?;
        let system = fs::stat("/")?;
        if st.st_dev == system.st_dev && st.st_ino == system.st_ino {
            return Err(Failure::Invalid);
        }
        let policy =
            match folder(&root, PRIVATE).and_then(|dir| read_small::<Policy>(&dir, SETTINGS)) {
                Ok(value) => value.validate()?,
                Err(Failure::Missing) => Policy::default(),
                Err(err) => return Err(err),
            };
        Ok(Self {
            root,
            writable,
            exported: None,
            policy: Mutex::new(policy),
            writer: Arc::new(Semaphore::new(1)),
        })
    }
    // Keep an open handle to the single publishable child, and protect
    // that directory itself even on case-insensitive file systems.
    pub fn pin_export(&mut self, name: &str) -> Result<()> {
        component(name)?;
        self.exported = Some(folder(&self.root, name)?);
        Ok(())
    }
    pub fn matches(&self, root: &Path, child: Option<&str>) -> Result<()> {
        let same = |left: &File, right: &Path| -> Result<()> {
            let a = fs::fstat(left)?;
            let b = fs::lstat(right)?;
            if (a.st_dev, a.st_ino) != (b.st_dev, b.st_ino) {
                return Err(Failure::Forbidden);
            }
            Ok(())
        };
        same(&self.root, root)?;
        if let (Some(dir), Some(name)) = (&self.exported, child) {
            same(dir, &root.join(name))?;
        }
        Ok(())
    }
    fn movable(&self, parent: &File, name: &str) -> Result<()> {
        if metadata(parent, name)?.directory
            && let Some(pin) = &self.exported
        {
            let a = fs::fstat(pin)?;
            let b = fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW)?;
            if (a.st_dev, a.st_ino) == (b.st_dev, b.st_ino) {
                return Err(Failure::Forbidden);
            }
        }
        Ok(())
    }
    pub fn summary(&self) -> Result<Summary> {
        let space = storage::from_stat(fs::fstatvfs(&self.root)?).ok_or(Failure::Io)?;
        let policy = *self.policy.lock().unwrap();
        let warning = (space.used as u128) * 100
            >= (space.used as u128 + space.available as u128) * u128::from(policy.warn_percent);
        Ok(Summary { space, writable: self.writable, policy, warning, max_upload: MAX_UPLOAD })
    }
    fn write(&self) -> Result<OwnedSemaphorePermit> {
        if !self.writable {
            return Err(Failure::Forbidden);
        }
        self.writer.clone().try_acquire_owned().map_err(|_| Failure::Busy)
    }
    fn ensure_free(&self, length: u64) -> Result<()> {
        let report = self.summary()?;
        if !report.policy.permits(report.space.available, length) {
            return Err(Failure::NoSpace);
        }
        Ok(())
    }
    pub fn set_policy(&self, policy: Policy) -> Result<Summary> {
        let _permit = self.write()?;
        let policy = policy.validate()?;
        let dir = create_private(&self.root, PRIVATE)?;
        let (mut pending, mut file) =
            Pending::create(dir.try_clone()?, SETTINGS.to_string(), None)?;
        file.write_all(&serde_json::to_vec(&policy).map_err(|_| Failure::Invalid)?)?;
        file.sync_all()?;
        // Replacing the private policy is the only overwrite in this module.
        fs::renameat(&dir, pending.temp.as_str(), &dir, SETTINGS)?;
        pending.temp.clear();
        *self.policy.lock().unwrap() = policy;
        self.summary()
    }
    fn dir(&self, path: &str) -> Result<File> {
        check_path(path)?;
        let mut dir = self.root.try_clone()?;
        if !path.is_empty() {
            for part in path.split('/') {
                dir = folder(&dir, part)?;
            }
        }
        Ok(dir)
    }
    fn split<'a>(&self, path: &'a str) -> Result<(File, &'a str)> {
        check_path(path)?;
        if path.is_empty() {
            return Err(Failure::Invalid);
        }
        let (prefix, name) = path.rsplit_once('/').unwrap_or(("", path));
        Ok((self.dir(prefix)?, name))
    }
    pub fn list(&self, path: &str) -> Result<Vec<Entry>> {
        let dir = self.dir(path)?;
        let mut out = Vec::new();
        each_name(&dir, |name| {
            match metadata(&dir, name) {
                Ok(item) => out.push(item),
                Err(Failure::Missing | Failure::Forbidden) => {}
                Err(e) => return Err(e),
            }
            Ok(())
        })?;
        out.sort_by(|a, b| b.directory.cmp(&a.directory).then(a.name.cmp(&b.name)));
        Ok(out)
    }
    pub fn download(&self, path: &str) -> Result<File> {
        let (dir, name) = self.split(path)?;
        regular(&dir, name)
    }
    pub fn mkdir(&self, path: &str) -> Result<()> {
        let _permit = self.write()?;
        let (dir, name) = self.split(path)?;
        self.ensure_free(0)?;
        fs::mkdirat(&dir, name, Mode::from_raw_mode(0o700))?;
        Ok(())
    }
    pub fn rename(&self, src: &str, dst: &str) -> Result<()> {
        let _permit = self.write()?;
        let (parent, name) = self.split(src)?;
        let (dest, to) = self.split(dst)?;
        self.movable(&parent, name)?;
        move_new(&parent, name, &dest, to)
    }
    pub fn upload(&self, path: &str, bytes: u64) -> Result<(Pending, File)> {
        let permit = self.write()?;
        if bytes > MAX_UPLOAD {
            return Err(Failure::TooLarge);
        }
        let (dir, name) = self.split(path)?;
        match fs::statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW) {
            Err(Errno::NOENT) => {}
            Ok(_) => return Err(Failure::Conflict),
            Err(e) => return Err(e.into()),
        }
        self.ensure_free(bytes)?;
        // Never stage an incomplete upload inside an SMB/NFS export.
        let (mut pending, file) =
            Pending::create(self.root.try_clone()?, name.to_owned(), Some(permit))?;
        pending.destination = Some(dir);
        Ok((pending, file))
    }
    pub fn recycle(&self, path: &str) -> Result<Recycled> {
        let _permit = self.write()?;
        let (dir, name) = self.split(path)?;
        self.movable(&dir, name)?;
        let trash = create_private(&create_private(&self.root, PRIVATE)?, "trash")?;
        let id = unique()?;
        let info = Recycled {
            id: id.clone(),
            path: path.to_owned(),
            time: crate::sampler::unix_now() as u64,
        };
        fs::mkdirat(&trash, id.as_str(), Mode::from_raw_mode(0o700))?;
        let slot = folder(&trash, &id)?;
        let result = (|| {
            let mut meta = new_file(&slot, "item.json")?;
            meta.write_all(&serde_json::to_vec(&info).map_err(|_| Failure::Invalid)?)?;
            meta.sync_all()?;
            move_new(&dir, name, &slot, "payload")
        })();
        if result.is_err() {
            cleanup_slot(&trash, &id, &slot);
        }
        result.map(|_| info)
    }
    pub fn recycled(&self) -> Result<Vec<Recycled>> {
        let trash = match folder(&self.root, PRIVATE).and_then(|d| folder(&d, "trash")) {
            Ok(d) => d,
            Err(Failure::Missing) => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut items = Vec::new();
        each_name(&trash, |id| {
            if let Ok((_, entry)) = read_slot(&trash, id) {
                items.push(entry)
            }
            Ok(())
        })?;
        items.sort_by_key(|s| std::cmp::Reverse(s.time));
        Ok(items)
    }
    pub fn restore(&self, id: &str) -> Result<()> {
        let _permit = self.write()?;
        let trash = folder(&folder(&self.root, PRIVATE)?, "trash")?;
        let (slot, info) = read_slot(&trash, id)?;
        let (dir, name) = self.split(&info.path)?;
        move_new(&slot, "payload", &dir, name)?;
        cleanup_slot(&trash, id, &slot);
        Ok(())
    }
}

fn read_slot(trash: &File, id: &str) -> Result<(File, Recycled)> {
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Failure::Invalid);
    }
    let slot = folder(trash, id)?;
    let info = read_small::<Recycled>(&slot, "item.json")?;
    if info.id != id {
        return Err(Failure::Invalid);
    }
    check_path(&info.path)?;
    metadata(&slot, "payload")?;
    Ok((slot, info))
}
fn cleanup_slot(trash: &File, id: &str, slot: &File) {
    let _ = fs::unlinkat(slot, "item.json", AtFlags::empty());
    let _ = fs::unlinkat(trash, id, AtFlags::REMOVEDIR);
}
pub(crate) fn new_file(dir: &File, name: &str) -> Result<File> {
    Ok(File::from(fs::openat(
        dir,
        name,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::from_raw_mode(0o600),
    )?))
}

/// Uploads are invisible until the final no-replace rename. Cancellation drops the staging file.
pub struct Pending {
    dir: File,
    destination: Option<File>,
    temp: String,
    name: String,
    _permit: Option<OwnedSemaphorePermit>,
}
impl Pending {
    fn create(
        dir: File,
        name: String,
        permit: Option<OwnedSemaphorePermit>,
    ) -> Result<(Self, File)> {
        let temp = format!(".rbay-{}.part", unique()?);
        let file = new_file(&dir, &temp)?;
        Ok((Self { dir, destination: None, temp, name, _permit: permit }, file))
    }
    pub fn finish(mut self, workspace: &Workspace) -> Result<()> {
        workspace.ensure_free(0)?;
        move_new(
            &self.dir,
            &self.temp,
            self.destination.as_ref().unwrap_or(&self.dir),
            &self.name,
        )?;
        self.temp.clear();
        Ok(())
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
        if !self.temp.is_empty() {
            let _ = fs::unlinkat(&self.dir, self.temp.as_str(), AtFlags::empty());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs as os;
    struct TestRoot(std::path::PathBuf);
    impl TestRoot {
        fn new() -> Self {
            let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(unique().unwrap());
            os::create_dir_all(p.parent().unwrap()).unwrap();
            os::create_dir(&p).unwrap();
            Self(p)
        }
        fn open(&self, write: bool) -> Workspace {
            Workspace::open(&self.0, write).unwrap()
        }
    }
    impl Drop for TestRoot {
        fn drop(&mut self) {
            os::remove_dir_all(&self.0).unwrap()
        }
    }

    #[test]
    fn scope_is_explicit_and_does_not_follow_links() {
        use std::os::unix::fs::symlink;
        let root = TestRoot::new();
        let outside = TestRoot::new();
        let secret = outside.0.join("note");
        os::write(&secret, b"out").unwrap();
        symlink(&outside.0, root.0.join("redirect")).unwrap();
        symlink(&secret, root.0.join("link")).unwrap();
        os::hard_link(&secret, root.0.join("hard")).unwrap();
        assert!(Workspace::open(Path::new("/"), false).is_err());
        assert!(Workspace::open(Path::new("."), false).is_err());
        assert!(Workspace::open(&root.0.join("redirect"), true).is_err());
        assert!(Workspace::open(&root.0.join("redirect/"), true).is_err());
        assert!(Workspace::open(&root.0.join("redirect/."), true).is_err());
        let ws = root.open(true);
        for name in [
            "../note",
            "redirect/note",
            "link",
            "hard",
            "/note",
            ".rbay/f",
            "a//b",
            "../",
            "a\\b",
            "a/./b",
            "a\nb",
            "a\0b",
        ] {
            assert!(ws.download(name).is_err(), "{name:?}");
            assert!(ws.upload(name, 1).is_err(), "{name:?}");
            assert!(ws.recycle(name).is_err(), "{name:?}");
        }
        assert!(ws.list("").unwrap().is_empty());
        assert!(ws.list("redirect").is_err());
        assert!(ws.mkdir("redirect/new").is_err());
        assert_eq!(os::read(secret).unwrap(), b"out");
    }

    #[test]
    fn aborted_and_racing_uploads_do_not_clobber() {
        let root = TestRoot::new();
        let ws = root.open(true);
        {
            let (_partial, mut stream) = ws.upload("sample", 9).unwrap();
            stream.write_all(b"a").unwrap();
            assert_eq!(ws.mkdir("busy"), Err(Failure::Busy));
            assert!(ws.list("").unwrap().is_empty());
        }
        assert_eq!(os::read_dir(&root.0).unwrap().count(), 0);
        let (pending, _) = ws.upload("sample", 4).unwrap();
        os::write(root.0.join("sample"), b"other").unwrap();
        assert_eq!(pending.finish(&ws), Err(Failure::Conflict));
        assert_eq!(os::read(root.0.join("sample")).unwrap(), b"other");
        assert!(matches!(ws.upload("big", MAX_UPLOAD + 1), Err(Failure::TooLarge)));
    }

    #[test]
    fn storage_policy_is_persistent_and_enforced() {
        let root = TestRoot::new();
        let ws = root.open(true);
        let policy = Policy { warn_percent: 70, reserve_mib: 1 << 30 };
        assert!(ws.set_policy(Policy { warn_percent: 0, ..policy }).is_err());
        assert_eq!(ws.set_policy(policy).unwrap().policy, policy);
        drop(ws);
        let ws = root.open(true);
        assert_eq!(ws.summary().unwrap().policy, policy);
        assert!(matches!(ws.upload("file", 12), Err(Failure::NoSpace)));
        assert!(ws.list("").unwrap().is_empty());
        let original = Policy::default();
        assert!(original.permits(64 * MIB + 200, 200));
        assert!(!original.permits(64 * MIB + 200, 201));
        assert!(!original.permits(3, u64::MAX));
        assert!(matches!(root.open(false).set_policy(original), Err(Failure::Forbidden)));
    }

    #[test]
    fn restore_never_overwrites_and_refuses_corrupt_paths() {
        let root = TestRoot::new();
        let ws = root.open(true);
        ws.mkdir("photos").unwrap();
        os::write(root.0.join("photos/file"), b"photo").unwrap();
        let old = ws.recycle("photos").unwrap();
        assert_eq!(ws.recycled().unwrap()[0].path, "photos");
        assert!(matches!(root.open(false).restore(&old.id), Err(Failure::Forbidden)));
        ws.mkdir("photos").unwrap();
        assert_eq!(ws.restore(&old.id), Err(Failure::Conflict));
        ws.rename("photos", "new").unwrap();
        ws.restore(&old.id).unwrap();
        assert_eq!(os::read(root.0.join("photos/file")).unwrap(), b"photo");
        assert!(ws.recycled().unwrap().is_empty());
        let mut bad = ws.recycle("photos").unwrap();
        bad.path = "../invalid".into();
        os::write(
            root.0.join(PRIVATE).join("trash").join(&bad.id).join("item.json"),
            serde_json::to_vec(&bad).unwrap(),
        )
        .unwrap();
        assert_eq!(ws.restore(&bad.id), Err(Failure::Invalid));
    }
}
