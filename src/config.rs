//! Settings in `%LOCALAPPDATA%\MiSymbols\settings.txt`.
//!
//! The file is in a user-writable place while the app runs elevated, so it is
//! treated as untrusted: bounded size, unknown lines ignored, no links followed,
//! and replaced (never overwritten in place) on save. Checking a path and then
//! using it would leave time to swap a folder for a junction, so every folder on
//! the way is held open while the file is used, and the file is checked, written,
//! renamed and deleted through its own handle.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    FileDispositionInfo, FileRenameInfo, GetFinalPathNameByHandleW, SetFileInformationByHandle,
    DELETE, FILE_DISPOSITION_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_NAME_NORMALIZED, FILE_RENAME_INFO, FILE_SHARE_READ,
    FILE_SHARE_WRITE,
};
use windows::Win32::UI::Shell::FOLDERID_LocalAppData;

use crate::data::EMOJIS;

const FILE: &str = "settings.txt";
const MAX_BYTES: u64 = 64 * 1024;
const REPARSE_POINT: u32 = 0x400;

#[derive(Default, Debug, PartialEq)]
pub struct Settings {
    pub paused: bool,
    /// Emoji index to skin tone (1-5).
    pub tones: HashMap<u16, u8>,
}

fn key(emoji: &str) -> String {
    emoji
        .chars()
        .map(|c| format!("{:x}", c as u32))
        .collect::<Vec<_>>()
        .join("-")
}

impl Settings {
    pub fn parse(text: &str) -> Self {
        let toned: HashMap<String, u16> = EMOJIS
            .iter()
            .enumerate()
            .filter(|(_, e)| e.tones.is_some())
            .map(|(i, e)| (key(e.text), i as u16))
            .collect();
        let mut settings = Settings::default();
        for line in text.lines() {
            let mut fields = line.split('\t');
            match (fields.next(), fields.next(), fields.next()) {
                (Some("paused"), Some("1"), None) => settings.paused = true,
                (Some("tone"), Some(emoji), Some(tone)) => {
                    let tone = tone.parse::<u8>().ok().filter(|t| (1..=5).contains(t));
                    if let (Some(&index), Some(tone)) = (toned.get(emoji), tone) {
                        settings.tones.insert(index, tone);
                    }
                }
                _ => {}
            }
        }
        settings
    }

    pub fn serialize(&self) -> String {
        let mut lines: Vec<String> = self
            .tones
            .iter()
            .filter_map(|(&i, &t)| {
                let emoji = EMOJIS.get(usize::from(i))?;
                Some(format!("tone\t{}\t{t}\n", key(emoji.text)))
            })
            .collect();
        lines.sort();
        if self.paused {
            lines.push("paused\t1\n".into());
        }
        lines.concat()
    }

    pub fn load(dir: &Path) -> Self {
        let read = || -> io::Result<String> {
            let folders = hold(dir, false)?;
            let file = open_in(&folders, FILE, OpenOptions::new().read(true))?;
            let mut text = String::new();
            file.take(MAX_BYTES).read_to_string(&mut text)?;
            Ok(text)
        };
        read().map(|t| Self::parse(&t)).unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let folders = hold(dir, true)?;
        let name = format!("settings.{}.tmp", std::process::id());
        let _ = remove_in(&folders, &name);
        // A fresh file renamed over the old one replaces a link rather than
        // writing through it.
        let mut file = open_in(
            &folders,
            &name,
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .access_mode(FILE_GENERIC_WRITE.0 | FILE_GENERIC_READ.0 | DELETE.0)
                .share_mode(0),
        )?;
        file.write_all(self.serialize().as_bytes())?;
        // Still open, so the folder is not empty and cannot become a junction.
        let renamed = rename(&file, &folders.path().join(FILE));
        if renamed.is_err() {
            let _ = delete_open(&file);
        }
        renamed
    }
}

fn refused() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "link")
}

/// Fails if the open file or folder is itself a symbolic link or junction.
fn refuse_link(file: &File) -> io::Result<()> {
    if file.metadata()?.file_attributes() & REPARSE_POINT != 0 {
        return Err(refused());
    }
    Ok(())
}

/// Where an open file or folder really is.
fn location(file: &File) -> io::Result<PathBuf> {
    let mut buffer = vec![0u16; 1024];
    let handle = HANDLE(file.as_raw_handle());
    let length =
        unsafe { GetFinalPathNameByHandleW(handle, &mut buffer, FILE_NAME_NORMALIZED) } as usize;
    if length == 0 || length >= buffer.len() {
        return Err(io::Error::last_os_error());
    }
    Ok(OsString::from_wide(&buffer[..length]).into())
}

/// Opens `path` itself (not what a link there points to) and checks that it is
/// no link and, when `parent` is given, that it really is inside it.
fn open_checked(path: &Path, options: &mut OpenOptions, parent: Option<&File>) -> io::Result<File> {
    let file = options.custom_flags(FLAGS).open(path)?;
    refuse_link(&file)?;
    if let Some(parent) = parent {
        if location(&file)?.parent() != Some(location(parent)?.as_path()) {
            return Err(refused());
        }
    }
    Ok(file)
}

const FLAGS: u32 = FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0;

/// The folders from the drive down to a directory, held so that none of them
/// can be renamed, deleted or replaced: nobody else may open them to delete.
struct Folders {
    path: PathBuf,
    open: Vec<File>,
}

impl Folders {
    fn path(&self) -> &Path {
        &self.path
    }
}

fn hold(dir: &Path, create: bool) -> io::Result<Folders> {
    let dir = std::path::absolute(dir)?;
    let mut chain: Vec<&Path> = dir.ancestors().collect();
    chain.reverse();
    let mut open: Vec<File> = Vec::with_capacity(chain.len());
    // The drive itself (and a prefix without a root) cannot be swapped.
    for folder in chain.into_iter().filter(|f| f.parent().is_some()) {
        if create {
            match fs::create_dir(folder) {
                Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
                _ => {}
            }
        }
        let mut options = OpenOptions::new();
        options
            .read(true)
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0);
        let held = open_checked(folder, &mut options, open.last())?;
        open.push(held);
    }
    Ok(Folders { path: dir, open })
}

fn open_in(folders: &Folders, name: &str, options: &mut OpenOptions) -> io::Result<File> {
    open_checked(&folders.path.join(name), options, folders.open.last())
}

fn information<T>(
    file: &File,
    class: windows::Win32::Storage::FileSystem::FILE_INFO_BY_HANDLE_CLASS,
    value: *const T,
    size: usize,
) -> io::Result<()> {
    let handle = HANDLE(file.as_raw_handle());
    unsafe { SetFileInformationByHandle(handle, class, value.cast(), size as u32) }
        .map_err(io::Error::other)
}

/// Renames an open file, replacing whatever has the new name.
fn rename(file: &File, to: &Path) -> io::Result<()> {
    let name: Vec<u16> = to.as_os_str().encode_wide().collect();
    let size = std::mem::size_of::<FILE_RENAME_INFO>() + name.len() * 2;
    // Aligned room for the header and the name that follows it.
    let mut buffer = vec![0u64; size.div_ceil(8)];
    let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    unsafe {
        (*info).Anonymous.ReplaceIfExists = true;
        (*info).FileNameLength = (name.len() * 2) as u32;
        let target = std::ptr::addr_of_mut!((*info).FileName).cast::<u16>();
        std::ptr::copy_nonoverlapping(name.as_ptr(), target, name.len());
    }
    information(file, FileRenameInfo, info, size)
}

/// Deletes an open file (opened with `DELETE`) once it is closed.
fn delete_open(file: &File) -> io::Result<()> {
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    information(
        file,
        FileDispositionInfo,
        &info,
        std::mem::size_of_val(&info),
    )
}

fn remove_in(folders: &Folders, name: &str) -> io::Result<()> {
    let file = open_in(folders, name, OpenOptions::new().access_mode(DELETE.0))?;
    delete_open(&file)
}

pub fn default_dir() -> Option<PathBuf> {
    crate::win::known_folder(&FOLDERID_LocalAppData).map(|p| p.join("MiSymbols"))
}

/// Removes what `save` creates; anything else in the folder is left alone.
pub fn delete(dir: &Path) {
    let Ok(mut folders) = hold(dir, false) else {
        return;
    };
    let _ = remove_in(&folders, FILE);
    // Its parents stay held. Removing a folder never follows a link there.
    folders.open.pop();
    let _ = fs::remove_dir(folders.path());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thumbs_up() -> u16 {
        EMOJIS.iter().position(|e| e.text == "\u{1f44d}").unwrap() as u16
    }

    #[test]
    fn round_trip() {
        let mut settings = Settings {
            paused: true,
            ..Default::default()
        };
        settings.tones.insert(thumbs_up(), 3);
        assert_eq!(Settings::parse(&settings.serialize()), settings);
        assert_eq!(settings.serialize(), "tone\t1f44d\t3\npaused\t1\n");
    }

    #[test]
    fn garbage_is_ignored() {
        let text = "tone\t1f44d\t9\ntone\t1f600\t2\ntone\tzz\t1\npaused\tyes\n\0\u{feff}x\t\t\t";
        assert_eq!(Settings::parse(text), Settings::default());
    }

    #[test]
    fn save_and_load() {
        let dir = std::env::temp_dir().join(format!("misymbols-config-{}", std::process::id()));
        let mut settings = Settings::default();
        settings.tones.insert(thumbs_up(), 2);
        settings.save(&dir).unwrap();
        settings.save(&dir).unwrap();
        assert_eq!(Settings::load(&dir), settings);
        delete(&dir);
        assert!(!dir.exists());
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("misymbols-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn junction(link: &Path, to: &Path) {
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([link, to])
            .output()
            .unwrap();
        assert!(made.status.success());
    }

    #[test]
    fn nothing_is_read_written_or_deleted_through_a_junction() {
        let root = scratch("junction");
        let target = root.join("target");
        fs::create_dir_all(target.join("inner")).unwrap();
        for folder in [&target, &target.join("inner")] {
            fs::write(folder.join(FILE), "paused\t1\n").unwrap();
        }
        junction(&root.join("link"), &target);
        // As the settings folder itself, and higher up the path.
        for dir in [root.join("link"), root.join("link").join("inner")] {
            let real = fs::canonicalize(&dir).unwrap();
            assert_eq!(Settings::load(&dir), Settings::default(), "{dir:?}");
            assert!(Settings::default().save(&dir).is_err(), "{dir:?}");
            delete(&dir);
            assert_eq!(fs::read_to_string(real.join(FILE)).unwrap(), "paused\t1\n");
        }
        // Nor is a missing folder created through one.
        let new = root.join("link").join("new");
        assert!(Settings::default().save(&new).is_err());
        assert!(!target.join("new").exists());
        fs::remove_dir(root.join("link")).unwrap();
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn held_folders_cannot_be_swapped() {
        let root = scratch("held");
        let dir = root.join("a").join("b");
        let folders = hold(&dir, true).unwrap();
        assert!(fs::rename(&dir, root.join("a").join("c")).is_err());
        assert!(fs::rename(root.join("a"), root.join("d")).is_err());
        assert!(fs::remove_dir(&dir).is_err());
        drop(folders);
        fs::rename(&dir, root.join("a").join("c")).unwrap();
        fs::remove_dir_all(&root).unwrap();
    }
}
