use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path};

use axle_hash::{Hash, Inputs};
use axle_run::{Line, Stream};
use serde::{Deserialize, Serialize};

use crate::Error;

const META: &str = "meta.json";
const LOG: &str = "log";
const FILES: &str = "files/";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    pub hash: Hash,
    pub inputs: Inputs,
    pub outputs: Vec<String>,
    pub removed: Vec<String>,
    pub duration_ms: u64,
    pub created: u64,
}

#[derive(Debug)]
pub struct Entry {
    pub meta: Meta,
    pub log: Vec<Line>,
}

pub(crate) fn write(target: &Path, root: &Path, meta: &Meta, log: &[Line]) -> Result<(), Error> {
    let file = File::create(target).map_err(Error::folder(target))?;
    let encoder = zstd::Encoder::new(file, 3).map_err(Error::folder(target))?;
    let mut archive = tar::Builder::new(encoder);
    archive.follow_symlinks(false);
    let meta_text = serde_json::to_vec(meta).expect("an entry's details always serialize to JSON");
    append(
        &mut archive,
        META,
        meta_text.len() as u64,
        meta_text.as_slice(),
        0o644,
    )
    .map_err(Error::folder(target))?;
    let log = encode(log);
    append(&mut archive, LOG, log.len() as u64, log.as_slice(), 0o644)
        .map_err(Error::folder(target))?;
    for path in &meta.outputs {
        let full = root.join(path);
        let name = format!("{FILES}{path}");
        let metadata = fs::symlink_metadata(&full).map_err(Error::read(path))?;
        if metadata.is_symlink() {
            let target_path = fs::read_link(&full).map_err(Error::read(path))?;
            let mut header = tar::Header::new_gnu();
            header.set_entry_type(tar::EntryType::Symlink);
            header.set_size(0);
            header.set_mode(0o777);
            archive
                .append_link(&mut header, &name, target_path)
                .map_err(Error::read(path))?;
        } else {
            let file = File::open(&full).map_err(Error::read(path))?;
            let length = file.metadata().map_err(Error::read(path))?.len();
            append(&mut archive, &name, length, file, mode(&metadata))
                .map_err(Error::read(path))?;
        }
    }
    archive
        .into_inner()
        .and_then(zstd::Encoder::finish)
        .and_then(|mut file| file.flush())
        .map_err(Error::folder(target))
}

fn append<W: Write>(
    archive: &mut tar::Builder<W>,
    name: &str,
    length: u64,
    content: impl Read,
    mode: u32,
) -> io::Result<()> {
    let mut header = tar::Header::new_gnu();
    header.set_size(length);
    header.set_mode(mode);
    header.set_entry_type(tar::EntryType::Regular);
    archive.append_data(&mut header, name, content.take(length))
}

#[cfg(unix)]
fn mode(metadata: &fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    if metadata.permissions().mode() & 0o111 == 0 {
        0o644
    } else {
        0o755
    }
}

#[cfg(not(unix))]
const fn mode(_: &fs::Metadata) -> u32 {
    0o644
}

fn encode(log: &[Line]) -> Vec<u8> {
    let mut encoded = Vec::new();
    for line in log {
        encoded.push(u8::from(line.stream == Stream::Stderr));
        encoded.extend_from_slice(
            &u32::try_from(line.text.len())
                .unwrap_or(u32::MAX)
                .to_le_bytes(),
        );
        encoded.extend_from_slice(&line.text);
    }
    encoded
}

fn decode(mut encoded: &[u8]) -> Option<Vec<Line>> {
    let mut log = Vec::new();
    while let Some((&stream, rest)) = encoded.split_first() {
        let length = usize::try_from(u32::from_le_bytes(rest.get(..4)?.try_into().ok()?)).ok()?;
        let text = rest.get(4..4 + length)?.to_vec();
        encoded = &rest[4 + length..];
        let stream = if stream == 0 {
            Stream::Stdout
        } else {
            Stream::Stderr
        };
        log.push(Line { stream, text });
    }
    Some(log)
}

struct Bounded<R> {
    inner: R,
    left: u64,
}

impl<R: Read> Read for Bounded<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buffer)?;
        self.left = self
            .left
            .checked_sub(read as u64)
            .ok_or_else(|| io::Error::from(io::ErrorKind::FileTooLarge))?;
        Ok(read)
    }
}

type Archive = tar::Archive<Bounded<zstd::Decoder<'static, io::BufReader<File>>>>;

fn open(path: &Path, largest: u64) -> io::Result<Archive> {
    Ok(tar::Archive::new(Bounded {
        inner: zstd::Decoder::new(File::open(path)?)?,
        left: largest,
    }))
}

pub(crate) fn read(path: &Path, hash: &Hash, largest: u64) -> Result<Entry, Error> {
    let [meta, log] = members(path, hash, largest, [META, LOG])?;
    let meta = parse_meta(&meta, hash)?;
    let log = decode(&log).ok_or_else(|| damaged(hash, "its log is cut short".to_owned()))?;
    Ok(Entry { meta, log })
}

pub(crate) fn read_meta(path: &Path, hash: &Hash, largest: u64) -> Result<Meta, Error> {
    let [meta] = members(path, hash, largest, [META])?;
    parse_meta(&meta, hash)
}

fn damaged(hash: &Hash, reason: String) -> Error {
    Error::Damaged {
        hash: hash.to_string(),
        reason,
    }
}

fn unreadable(hash: &Hash) -> impl Fn(io::Error) -> Error + '_ {
    move |error| {
        if error.kind() == io::ErrorKind::FileTooLarge {
            Error::TooLarge {
                hash: hash.to_string(),
            }
        } else {
            damaged(hash, error.to_string())
        }
    }
}

fn members<const N: usize>(
    path: &Path,
    hash: &Hash,
    largest: u64,
    names: [&str; N],
) -> Result<[Vec<u8>; N], Error> {
    let mut archive = open(path, largest).map_err(unreadable(hash))?;
    let mut entries = archive.entries().map_err(unreadable(hash))?;
    let mut contents = [const { Vec::new() }; N];
    for (name, content) in names.into_iter().zip(&mut contents) {
        entries
            .next()
            .ok_or_else(|| damaged(hash, format!("{name} is missing")))?
            .and_then(|mut entry| entry.read_to_end(content))
            .map_err(unreadable(hash))?;
    }
    Ok(contents)
}

fn parse_meta(text: &[u8], hash: &Hash) -> Result<Meta, Error> {
    let meta: Meta = serde_json::from_slice(text)
        .map_err(|error| damaged(hash, format!("{META} doesn't parse: {error}")))?;
    if meta.hash != *hash {
        return Err(damaged(hash, "it belongs to another hash".to_owned()));
    }
    if let Some(file) = meta
        .outputs
        .iter()
        .chain(&meta.removed)
        .find(|file| !inside(file))
    {
        return Err(outside(hash, file));
    }
    Ok(meta)
}

pub(crate) fn restore(
    path: &Path,
    hash: &Hash,
    largest: u64,
    root: &Path,
    meta: &Meta,
) -> Result<(), Error> {
    let broken = unreadable(hash);
    let listed: HashSet<&str> = meta.outputs.iter().map(String::as_str).collect();
    let mut archive = open(path, largest).map_err(&broken)?;
    for entry in archive.entries().map_err(&broken)? {
        let mut entry = entry.map_err(&broken)?;
        let name = entry
            .path()
            .map_err(&broken)?
            .to_string_lossy()
            .replace('\\', "/");
        let Some(file) = name.strip_prefix(FILES) else {
            continue;
        };
        if !listed.contains(file) {
            return Err(damaged(
                hash,
                format!("it has a file that isn't one of its outputs: {file}"),
            ));
        }
        if !inside(file) || linked(root, file) {
            return Err(outside(hash, file));
        }
        restore_file(&mut entry, hash, root, file)?;
    }
    for file in &meta.removed {
        if linked(root, file) {
            return Err(outside(hash, file));
        }
        remove(&root.join(file)).map_err(Error::restore(file))?;
    }
    Ok(())
}

fn restore_file<R: Read>(
    entry: &mut tar::Entry<'_, R>,
    hash: &Hash,
    root: &Path,
    file: &str,
) -> Result<(), Error> {
    let target = root.join(file);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(Error::restore(file))?;
    }
    remove(&target).map_err(Error::restore(file))?;
    if entry.header().entry_type() == tar::EntryType::Symlink {
        let link = entry
            .link_name()
            .map_err(unreadable(hash))?
            .ok_or_else(|| damaged(hash, format!("the link {file} has no target")))?
            .into_owned();
        if !stays_inside(file, &link) {
            return Err(damaged(
                hash,
                format!("the link {file} points outside the repository"),
            ));
        }
        return symlink(&link, &target).map_err(Error::restore(file));
    }
    let mut output = File::create(&target).map_err(Error::restore(file))?;
    if let Err(error) = io::copy(entry, &mut output) {
        drop(output);
        let _ = remove(&target);
        return Err(if error.kind() == io::ErrorKind::FileTooLarge {
            unreadable(hash)(error)
        } else {
            Error::restore(file)(error)
        });
    }
    #[cfg(unix)]
    executable(&output, entry.header().mode().unwrap_or(0o644)).map_err(Error::restore(file))?;
    Ok(())
}

fn inside(file: &str) -> bool {
    !file.is_empty()
        && Path::new(file).components().all(|part| match part {
            Component::Normal(name) => !axle_paths::may_open_git(&name.to_string_lossy()),
            _ => false,
        })
}

fn stays_inside(file: &str, link: &Path) -> bool {
    let mut depth = Path::new(file).components().count().saturating_sub(1);
    for part in link.components() {
        match part {
            Component::Normal(name) if !axle_paths::may_open_git(&name.to_string_lossy()) => {
                depth += 1;
            }
            Component::CurDir => {}
            Component::ParentDir if depth > 0 => depth -= 1,
            _ => return false,
        }
    }
    true
}

fn linked(root: &Path, file: &str) -> bool {
    let mut folder = root.to_path_buf();
    let mut parts = Path::new(file).components().peekable();
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            break;
        }
        folder.push(part);
        if fs::symlink_metadata(&folder).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
            return true;
        }
    }
    false
}

fn outside(hash: &Hash, file: &str) -> Error {
    Error::Damaged {
        hash: hash.to_string(),
        reason: format!("it names a file outside the repository: {file}"),
    }
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(unix)]
fn symlink(link: &Path, target: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(link, target)
}

#[cfg(windows)]
fn symlink(link: &Path, target: &Path) -> io::Result<()> {
    std::os::windows::fs::symlink_file(link, target)
}

#[cfg(unix)]
fn executable(file: &File, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if mode & 0o111 == 0 {
        return Ok(());
    }
    let mut permissions = file.metadata()?.permissions();
    permissions.set_mode(permissions.mode() | 0o111);
    file.set_permissions(permissions)
}
