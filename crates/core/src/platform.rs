//! Platform adapters for paths, files and processes. Business logic (downloads, diagnostics) calls
//! these instead of carrying its own `cfg` branches, so the Linux daemon and the Windows Tauri host
//! share one implementation of each service.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
#[cfg(windows)]
const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;

/// The user's home directory: `$HOME` on Unix, `%USERPROFILE%` on Windows.
pub fn home_dir() -> PathBuf {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| PathBuf::from(if cfg!(windows) { "C:\\" } else { "/" }))
}

/// The user's Music directory. On Unix: `$XDG_MUSIC_DIR` if absolute, then the `user-dirs.dirs`
/// entry, else `$HOME/Music`. On Windows: `%USERPROFILE%\Music`; a Music folder redirected
/// elsewhere (for example to OneDrive) is not followed, and the user can pick it in settings.
pub fn music_dir() -> PathBuf {
    #[cfg(unix)]
    {
        if let Some(dir) = std::env::var_os("XDG_MUSIC_DIR").map(PathBuf::from) {
            if dir.is_absolute() {
                return dir;
            }
        }
        if let Some(dir) = xdg_user_music_dir() {
            return dir;
        }
    }
    home_dir().join("Music")
}

/// Parse `XDG_MUSIC_DIR="$HOME/Music"` out of `~/.config/user-dirs.dirs` (or `$XDG_CONFIG_HOME`).
#[cfg(unix)]
fn xdg_user_music_dir() -> Option<PathBuf> {
    let config_home = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home_dir().join(".config"));
    let text = std::fs::read_to_string(config_home.join("user-dirs.dirs")).ok()?;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some(rest) = line.strip_prefix("XDG_MUSIC_DIR=") else { continue };
        let value = rest.trim().trim_matches('"');
        let expanded = if let Some(tail) = value.strip_prefix("$HOME/") {
            home_dir().join(tail)
        } else if value == "$HOME" {
            home_dir()
        } else {
            PathBuf::from(value)
        };
        if expanded.is_absolute() {
            return Some(expanded);
        }
    }
    None
}

/// Find a command-line tool the way a shell would, plus the per-user install locations of common
/// Windows package managers (winget links, Scoop shims). An app started before the tool was
/// installed keeps its old `PATH`, so those folders are searched explicitly.
pub fn find_executable(name: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    if cfg!(windows) {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let winget = PathBuf::from(local).join("Microsoft").join("WinGet");
            dirs.push(winget.join("Links"));
            dirs.extend(winget_package_dirs(&winget.join("Packages")));
        }
        dirs.push(home_dir().join("scoop").join("shims"));
    }
    dirs.into_iter()
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(&file))
        .find(|candidate| candidate.is_file())
}

/// Where winget leaves portable tools when it cannot create a link (symlinks need Developer Mode
/// or elevation): it adds the package folder to the user's `PATH`, which a running app does not
/// see. Each package folder, its `bin`, and one level of versioned subfolders with their `bin`.
fn winget_package_dirs(packages: &Path) -> Vec<PathBuf> {
    let children = |dir: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                    .map(|entry| entry.path())
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut dirs = Vec::new();
    for package in children(packages) {
        dirs.push(package.join("bin"));
        for nested in children(&package) {
            dirs.push(nested.join("bin"));
            dirs.push(nested);
        }
        dirs.push(package);
    }
    dirs
}

/// `std::fs::canonicalize`, but in the form users and other programs expect. On Windows the
/// standard call returns a verbatim `\\?\C:\…` path; the prefix is dropped for ordinary drive
/// paths and kept for UNC shares and paths too long to work without it.
pub fn canonicalize(path: &Path) -> io::Result<PathBuf> {
    let canonical = std::fs::canonicalize(path)?;
    if cfg!(windows) {
        let text = canonical.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\") {
            let drive = rest.as_bytes();
            if drive.len() >= 3
                && drive[0].is_ascii_alphabetic()
                && drive[1] == b':'
                && drive[2] == b'\\'
                && rest.len() < 248
            {
                return Ok(PathBuf::from(rest));
            }
        }
    }
    Ok(canonical)
}

/// Reveal a file or folder in the desktop's file manager. The opener may stay alive for hours, so
/// it is reaped on a plain thread and never holds an async runtime open.
pub fn open_path(path: &Path) -> Result<(), String> {
    let opener = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut command = std::process::Command::new(opener);
    command.arg(path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child =
        command.spawn().map_err(|error| format!("Could not open {}: {error}", path.display()))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Create one directory readable only by this user. On Unix the mode is `0700`; on Windows the
/// directory inherits the per-user ACL of its parent. Fails if it already exists.
pub fn create_private_dir(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().mode(0o700).create(path)
    }
    #[cfg(not(unix))]
    std::fs::DirBuilder::new().create(path)
}

/// Hide a working folder from file managers. Unix already hides dot-prefixed names; Windows needs
/// the hidden attribute. Best effort: a folder that stays visible is cosmetic, never an error.
pub fn hide_path(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
        const INVALID_FILE_ATTRIBUTES: u32 = u32::MAX;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetFileAttributesW(name: *const u16) -> u32;
            fn SetFileAttributesW(name: *const u16, attributes: u32) -> i32;
        }
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        // Safe: `wide` is a NUL-terminated UTF-16 path that outlives both calls.
        unsafe {
            let current = GetFileAttributesW(wide.as_ptr());
            if current != INVALID_FILE_ATTRIBUTES && current & FILE_ATTRIBUTE_HIDDEN == 0 {
                SetFileAttributesW(wide.as_ptr(), current | FILE_ATTRIBUTE_HIDDEN);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = path;
}

/// Create a new file readable only by this user (`0600` on Unix, inherited ACL on Windows).
/// Fails if it already exists.
pub fn create_private_file(path: &Path) -> io::Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

/// Flush a finished file to disk. Windows only flushes handles opened with write access, so the
/// file is opened for writing there (without truncating it).
pub fn sync_file(path: &Path) -> io::Result<()> {
    if cfg!(windows) {
        std::fs::OpenOptions::new().write(true).open(path)?.sync_all()
    } else {
        File::open(path)?.sync_all()
    }
}

/// Make a rename inside `dir` durable. Unix needs the directory itself fsynced; Windows cannot open
/// a directory as a file without backup semantics, and NTFS journals the rename, so it is a no-op.
pub fn sync_dir(dir: &Path) -> io::Result<()> {
    if cfg!(windows) {
        let _ = dir;
        Ok(())
    } else {
        File::open(dir)?.sync_all()
    }
}

/// Configure a helper process to run in the background: its own process group (so the whole tree
/// can be stopped), lower CPU priority, and no console window on Windows.
pub fn background_command(command: &mut tokio::process::Command) {
    command.kill_on_drop(true);
    #[cfg(unix)]
    {
        command.process_group(0);
        // Only async-signal-safe operations execute between fork and exec.
        unsafe {
            command.pre_exec(|| {
                libc::nice(10);
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    command
        .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP | BELOW_NORMAL_PRIORITY_CLASS);
}

/// Owns a helper's process tree until released. Dropping it stops the helper and every process it
/// started (yt-dlp spawns FFmpeg): `SIGKILL` to the process group on Unix, `taskkill /T` on Windows.
pub struct ProcessTree(Option<u32>);

impl ProcessTree {
    /// Track the tree rooted at `pid`, which must be a child started with [`background_command`].
    pub fn new(pid: Option<u32>) -> Self {
        Self(pid)
    }

    /// The helper exited on its own; there is nothing left to stop.
    pub fn release(&mut self) {
        self.0 = None;
    }

    pub fn kill(&mut self) {
        let Some(pid) = self.0.take() else { return };
        #[cfg(unix)]
        // Safe: this process group was created for our own live child, never a supplied pid.
        unsafe {
            libc::kill(-(pid as i32), libc::SIGKILL);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .status();
        }
    }
}

impl Drop for ProcessTree {
    fn drop(&mut self) {
        self.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_dir_and_file_are_created_once() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("private");
        create_private_dir(&sub).unwrap();
        assert_eq!(create_private_dir(&sub).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        let file = sub.join("state.json");
        drop(create_private_file(&file).unwrap());
        assert_eq!(create_private_file(&file).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&sub).unwrap().permissions().mode() & 0o777, 0o700);
            assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn hidden_folders_stay_usable() {
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().join(".work");
        std::fs::create_dir(&work).unwrap();
        hide_path(&work);
        hide_path(&work);
        hide_path(&dir.path().join("missing"));
        std::fs::write(work.join("audio.part"), b"x").unwrap();
        assert!(work.is_dir() && work.join("audio.part").is_file());
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            assert_ne!(
                std::fs::metadata(&work).unwrap().file_attributes() & 0x2,
                0,
                "hidden attribute set"
            );
        }
    }

    #[test]
    fn finished_files_and_their_folder_can_be_synced() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("audio.opus");
        std::fs::write(&file, b"audio").unwrap();
        sync_file(&file).unwrap();
        sync_dir(dir.path()).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"audio", "sync never truncates");
        assert!(sync_file(&dir.path().join("missing")).is_err());
    }

    #[test]
    fn executables_are_found_on_path_and_missing_ones_are_not() {
        let shell = if cfg!(windows) { "cmd" } else { "sh" };
        let found = find_executable(shell).expect("the system shell is on PATH");
        assert!(found.is_absolute() && found.is_file());
        assert!(find_executable("ryotunes-no-such-tool-7f3a").is_none());
    }

    #[test]
    fn winget_package_folders_are_searched_to_their_bin_folders() {
        let root = tempfile::tempdir().unwrap();
        let flat = root.path().join("yt-dlp.yt-dlp_Microsoft.Winget.Source_8wekyb3d8bbwe");
        let nested = root
            .path()
            .join("Gyan.FFmpeg_Microsoft.Winget.Source_8wekyb3d8bbwe")
            .join("ffmpeg-9.1-full_build");
        std::fs::create_dir_all(&flat).unwrap();
        std::fs::create_dir_all(nested.join("bin")).unwrap();
        let dirs = winget_package_dirs(root.path());
        assert!(dirs.contains(&flat));
        assert!(dirs.contains(&nested.join("bin")));
        assert!(winget_package_dirs(&root.path().join("missing")).is_empty());
    }

    #[test]
    fn canonical_paths_are_plain_absolute_paths() {
        let dir = tempfile::tempdir().unwrap();
        let canonical = canonicalize(dir.path()).unwrap();
        assert!(canonical.is_absolute() && canonical.is_dir());
        assert!(!canonical.to_string_lossy().starts_with(r"\\?\"), "{}", canonical.display());
        assert_eq!(canonicalize(&canonical.join(".")).unwrap(), canonical);
    }

    #[test]
    fn music_dir_is_absolute_and_inside_home_by_default() {
        assert!(music_dir().is_absolute());
        assert!(home_dir().is_absolute());
    }

    #[tokio::test]
    async fn killing_the_tree_stops_a_running_helper() {
        let mut command = if cfg!(windows) {
            let mut c = tokio::process::Command::new("cmd");
            c.args(["/C", "ping -n 30 127.0.0.1 >NUL"]);
            c
        } else {
            let mut c = tokio::process::Command::new("sh");
            c.args(["-c", "sleep 30"]);
            c
        };
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        background_command(&mut command);
        let mut child = command.spawn().unwrap();
        let mut tree = ProcessTree::new(child.id());
        let started = std::time::Instant::now();
        tree.kill();
        let status = tokio::time::timeout(std::time::Duration::from_secs(10), child.wait())
            .await
            .expect("helper stopped after the tree was killed")
            .unwrap();
        assert!(!status.success());
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
    }

    #[tokio::test]
    async fn a_released_tree_is_left_alone() {
        let mut command = if cfg!(windows) {
            let mut c = tokio::process::Command::new("cmd");
            c.args(["/C", "exit 0"]);
            c
        } else {
            tokio::process::Command::new("true")
        };
        background_command(&mut command);
        let mut child = command.spawn().unwrap();
        let mut tree = ProcessTree::new(child.id());
        assert!(child.wait().await.unwrap().success());
        tree.release();
        drop(tree);
    }
}
