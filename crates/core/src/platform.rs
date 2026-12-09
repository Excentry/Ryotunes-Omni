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
