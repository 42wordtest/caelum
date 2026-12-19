use std::{
    fs::File,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod macos;
#[cfg(target_os = "macos")]
pub(super) use macos::{Capture, permission};

#[cfg(not(target_os = "macos"))]
pub(super) fn permission(_: bool) -> Result<bool, &'static str> {
    Ok(true)
}

pub(super) struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Process {
    fn spawn(command: &mut Command) -> std::io::Result<Self> {
        command
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(Self)
    }

    pub(super) fn finished(&mut self) -> Result<bool, &'static str> {
        match self.0.try_wait() {
            Ok(None) => Ok(false),
            Ok(Some(status)) if status.success() => Ok(true),
            _ => Err("Audio command failed."),
        }
    }
}

pub(super) fn hex() -> Result<PathBuf, &'static str> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let bin = std::env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("hex"));
    #[cfg(target_os = "macos")]
    let bin = [
        PathBuf::from("/Applications/Hex.app/Contents/MacOS/hex"),
        PathBuf::from("/opt/homebrew/bin/hex"),
        PathBuf::from("/usr/local/bin/hex"),
    ]
    .into_iter()
    .chain(bin);
    bin.into_iter()
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
        .ok_or("Install Hex and set up a speech model to record voice notes.")
}

pub(super) fn transcribe(hex: &Path, dir: &Path) -> Result<Process, &'static str> {
    let output = File::create(dir.join("transcript")).map_err(|_| "Cannot save transcript.")?;
    Process::spawn(
        Command::new(hex)
            .arg("transcribe")
            .arg(dir.join("note.wav"))
            .stdout(output),
    )
    .map_err(|_| "Cannot start Hex. Check your Hex installation.")
}

pub(super) fn play(dir: &Path) -> Result<Process, &'static str> {
    #[cfg(target_os = "macos")]
    let player = "/usr/bin/afplay";
    #[cfg(not(target_os = "macos"))]
    let player = "aplay";
    Process::spawn(Command::new(player).arg(dir.join("note.wav")))
        .map_err(|_| "Cannot start audio playback.")
}

#[cfg(not(target_os = "macos"))]
pub(super) struct Capture(Process);

#[cfg(not(target_os = "macos"))]
impl Capture {
    pub(super) fn start(path: &Path) -> Result<Self, &'static str> {
        Process::spawn(
            Command::new("arecord")
                .args([
                    "-q", "-t", "wav", "-f", "S16_LE", "-r", "16000", "-c", "1", "-d", "300",
                ])
                .arg(path),
        )
        .map(Self)
        .map_err(|_| "Install alsa-utils to record and play voice notes.")
    }

    pub(super) fn recording(&mut self) -> Result<bool, &'static str> {
        self.0
            .finished()
            .map(|done| !done)
            .map_err(|_| "Cannot record. Check your microphone and its access permissions.")
    }

    pub(super) fn stop(&mut self) {
        // Let arecord finalize the WAV header before handing it to Hex.
        unsafe { libc::kill(self.0.0.id() as libc::pid_t, libc::SIGINT) };
    }
}
