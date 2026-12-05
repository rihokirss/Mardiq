//! Self-update from GitHub releases. A new version is downloaded in the background, verified
//! against the embedded release key and swapped in after the application exits. Nothing here may
//! delay startup or interrupt work: an offline machine simply stays on its current version.
#![cfg_attr(not(windows), allow(dead_code))]
use crate::document::data_dir;
use anyhow::{Result, ensure};
use minisign_verify::{PublicKey, Signature};
use serde::Deserialize;
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};

const ENDPOINT: &str = "https://github.com/rihokirss/Mardiq/releases/latest/download/latest.json";
/// Public half of the release key. The private half signs releases and is never in the repository.
const RELEASE_KEY: &str = "RWTjgt5+3SrtO/geFcdIrGfjCnGVLRy5gfwSdLJYAj2cQGw8Zd5A+VRe";
const ASSET: &str = "mardiq.exe";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Deserialize)]
struct Manifest {
    version: String,
    url: String,
    signature: String,
}
fn number(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.split('.').map(|p| {
        p.parse::<u64>()
            .ok()
            .filter(|_| p.bytes().all(|b| b.is_ascii_digit()))
    });
    let v = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(v)
}
fn newer(candidate: &str) -> bool {
    matches!((number(candidate), number(VERSION)), (Some(a), Some(b)) if a > b)
}
/// The signature covers the file and, through the trusted comment, the version it was built as.
/// An old release therefore cannot be replayed under a newer version number.
fn verify(key: &str, bytes: &[u8], signature: &str, version: &str) -> Result<()> {
    let key = PublicKey::from_base64(key).map_err(|e| anyhow::anyhow!("{e}"))?;
    let signature = Signature::decode(signature).map_err(|e| anyhow::anyhow!("{e}"))?;
    key.verify(bytes, &signature, false)
        .map_err(|e| anyhow::anyhow!("Update signature rejected: {e}"))?;
    ensure!(
        signature.trusted_comment() == format!("version:{version} file:{ASSET}"),
        "Update was signed for a different version"
    );
    Ok(())
}
fn folder() -> PathBuf {
    data_dir().join("update")
}
fn staged(version: &str) -> PathBuf {
    folder().join(format!("mardiq-{version}.exe"))
}
fn error_file() -> PathBuf {
    data_dir().join("update-error.txt")
}
/// A failed installation leaves a note for the next launch and is not retried for that version.
fn give_up(version: &str, error: &str) {
    let _ = fs::create_dir_all(folder());
    let _ = fs::write(folder().join(format!("skip-{version}")), "");
    let _ = fs::write(error_file(), error);
}
/// The reason the last update could not be installed, reported once.
pub fn take_error() -> Option<String> {
    let path = error_file();
    let error = fs::read_to_string(&path).ok()?;
    let _ = fs::remove_file(path);
    // The helper leaves only its message; the version it failed on is already staged.
    if let Ok(entries) = fs::read_dir(folder()) {
        for name in entries.flatten().map(|e| e.file_name()) {
            if let Some(version) = name
                .to_str()
                .and_then(|n| n.strip_prefix("mardiq-")?.strip_suffix(".exe"))
            {
                let _ = fs::write(folder().join(format!("skip-{version}")), "");
            }
        }
    }
    Some(error.trim().to_owned()).filter(|e| !e.is_empty())
}
#[derive(Default)]
struct State {
    ready: Option<String>,
    announced: bool,
    #[cfg(windows)]
    manual: CheckStatus,
}

#[cfg(windows)]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum CheckStatus {
    #[default]
    Idle,
    Disabled,
    Checking,
    Current,
    Ready,
    Busy,
    InstallFailed,
    Failed,
}

#[derive(Default)]
pub struct Updates {
    state: Arc<Mutex<State>>,
    #[cfg(windows)]
    request: Option<std::sync::mpsc::Sender<()>>,
}
impl Updates {
    /// Version that will be installed when the application closes.
    pub fn ready(&self) -> Option<String> {
        self.state.lock().unwrap().ready.clone()
    }
    /// The same version, once, for an announcement.
    pub fn news(&self) -> Option<String> {
        let mut state = self.state.lock().unwrap();
        if state.announced {
            return None;
        }
        state.announced = state.ready.is_some();
        state.ready.clone()
    }
}

#[cfg(not(windows))]
impl Updates {
    pub fn start(_: eframe::egui::Context) -> Self {
        Self::default()
    }
    pub fn install_on_exit(&self) {}
}

#[cfg(windows)]
mod windows {
    use super::*;
    use anyhow::{Context, bail};
    use sha2::{Digest, Sha256};
    use std::{
        fs::{OpenOptions, TryLockError},
        os::windows::process::CommandExt,
        path::Path,
        process::Command,
        sync::mpsc::{self, RecvTimeoutError},
        time::{Duration, SystemTime},
    };

    const HIDDEN: u32 = 0x0800_0000; // CREATE_NO_WINDOW
    const INTERVAL: Duration = Duration::from_secs(12 * 60 * 60);
    /// Mardiq is often opened many times a day as a viewer. One instance asks; the rest wait.
    const QUIET: Duration = Duration::from_secs(6 * 60 * 60);

    fn system(tool: &str) -> Result<PathBuf> {
        Ok(
            PathBuf::from(std::env::var_os("SystemRoot").context("SystemRoot missing")?)
                .join("System32")
                .join(tool),
        )
    }
    /// The endpoint, and whether it is a local test server that may use plain HTTP.
    fn endpoint() -> (String, bool) {
        match std::env::var("MARDIQ_UPDATE") {
            Ok(url) if url.starts_with("http://127.0.0.1:") => (url, true),
            Ok(url) if url.starts_with("https://") => (url, false),
            _ => (ENDPOINT.into(), false),
        }
    }
    // Windows ships curl, which uses the system certificate store and proxy settings.
    fn download(url: &str, to: &Path, local: bool) -> Result<()> {
        ensure!(
            url.starts_with("https://") || local && url.starts_with("http://127.0.0.1:"),
            "The update address must use HTTPS"
        );
        let protocols = if local { "=http,https" } else { "=https" };
        let status = Command::new(system("curl.exe")?)
            .args(["--fail", "--silent", "--show-error", "--location"])
            .args(["--proto", protocols, "--proto-redir", protocols])
            .args(["--connect-timeout", "20", "--max-time", "600"])
            .args(["--max-filesize", "200000000", "--output"])
            .arg(to)
            .arg(url)
            .creation_flags(HIDDEN)
            .status()?;
        ensure!(status.success(), "Download failed");
        Ok(())
    }
    /// A verified download left by this or an earlier instance.
    fn waiting() -> Option<String> {
        let mut best: Option<String> = None;
        for entry in fs::read_dir(folder()).ok()?.flatten() {
            let name = entry.file_name();
            let Some(version) = name
                .to_str()
                .and_then(|n| n.strip_prefix("mardiq-")?.strip_suffix(".exe"))
            else {
                continue;
            };
            if !newer(version) {
                // Installed already, or superseded by the running version.
                let _ = fs::remove_file(entry.path());
                let _ = fs::remove_file(entry.path().with_extension("minisig"));
                let _ = fs::remove_file(folder().join(format!("skip-{version}")));
                continue;
            }
            if folder().join(format!("skip-{version}")).exists() {
                continue;
            }
            let checked = fs::read(entry.path())
                .ok()
                .zip(fs::read_to_string(entry.path().with_extension("minisig")).ok());
            match checked {
                Some((bytes, signature))
                    if verify(RELEASE_KEY, &bytes, &signature, version).is_ok() =>
                {
                    if best.as_deref().is_none_or(|b| number(version) > number(b)) {
                        best = Some(version.to_owned());
                    }
                }
                _ => {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        best
    }
    fn due(stamp: &Path) -> bool {
        std::env::var_os("MARDIQ_UPDATE").is_some()
            || fs::metadata(stamp)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|at| SystemTime::now().duration_since(at).ok())
                .is_none_or(|age| age >= QUIET)
    }
    fn check(manual: bool) -> Result<Option<CheckStatus>> {
        let dir = folder();
        fs::create_dir_all(&dir)?;
        // A manual check bypasses the timestamp, so serialize downloads across windows.
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("check.lock"))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(Some(CheckStatus::Busy)),
            Err(TryLockError::Error(e)) => return Err(e.into()),
        }
        let stamp = dir.join("checked");
        if !manual && !due(&stamp) {
            return Ok(None);
        }
        fs::File::create(stamp)?.set_modified(SystemTime::now())?;
        let (endpoint, local) = endpoint();
        let scratch = tempfile::tempdir_in(&dir)?;
        let listing = scratch.path().join("latest.json");
        download(&endpoint, &listing, local)?;
        let manifest: Manifest = serde_json::from_slice(&fs::read(&listing)?)?;
        // The version becomes part of a file name; accept digits and dots only.
        ensure!(
            number(&manifest.version).is_some(),
            "Invalid release version"
        );
        if !newer(&manifest.version) {
            return Ok(Some(CheckStatus::Current));
        }
        if dir.join(format!("skip-{}", manifest.version)).exists() {
            return Ok(Some(CheckStatus::InstallFailed));
        }
        let target = staged(&manifest.version);
        if !target.exists() {
            let part = scratch.path().join(ASSET);
            download(&manifest.url, &part, local)?;
            verify(
                RELEASE_KEY,
                &fs::read(&part)?,
                &manifest.signature,
                &manifest.version,
            )?;
            fs::write(target.with_extension("minisig"), &manifest.signature)?;
            fs::rename(part, target)?;
        }
        Ok(Some(CheckStatus::Ready))
    }
    impl Updates {
        pub fn start(ctx: eframe::egui::Context) -> Self {
            let off = std::env::var("MARDIQ_UPDATE").is_ok_and(|v| v == "off")
                || std::env::var_os("MARDIQ_CAPTURE").is_some();
            if off {
                return Self::default();
            }
            let (request, requests) = mpsc::channel();
            let updates = Self {
                request: Some(request),
                ..Default::default()
            };
            let state = updates.state.clone();
            std::thread::spawn(move || {
                // Automatic checks wait for the first frames. A manual click wakes the worker.
                let mut delay = Duration::from_secs(4);
                loop {
                    let manual = match requests.recv_timeout(delay) {
                        Ok(()) => true,
                        Err(RecvTimeoutError::Timeout) => false,
                        Err(RecvTimeoutError::Disconnected) => return,
                    };
                    let result = match check(manual) {
                        Ok(result) => result,
                        Err(e) => {
                            eprintln!("Update check failed: {e}");
                            Some(CheckStatus::Failed)
                        }
                    };
                    let ready = waiting();
                    let mut state = state.lock().unwrap();
                    let changed = state.ready != ready;
                    if changed {
                        state.ready = ready;
                        state.announced = false;
                    }
                    if manual {
                        state.manual = match result {
                            Some(CheckStatus::Current | CheckStatus::Ready)
                                if state.ready.is_some() =>
                            {
                                CheckStatus::Ready
                            }
                            Some(CheckStatus::Ready) | None => CheckStatus::Failed,
                            Some(status) => status,
                        };
                    }
                    drop(state);
                    if manual || changed {
                        ctx.request_repaint();
                    }
                    delay = INTERVAL;
                }
            });
            updates
        }
        pub fn manual_status(&self) -> CheckStatus {
            if self.request.is_none() {
                CheckStatus::Disabled
            } else {
                self.state.lock().unwrap().manual
            }
        }
        pub fn check_now(&self) {
            let Some(request) = &self.request else { return };
            let mut state = self.state.lock().unwrap();
            if state.manual != CheckStatus::Checking {
                state.manual = if request.send(()).is_ok() {
                    CheckStatus::Checking
                } else {
                    CheckStatus::Failed
                };
            }
        }
        /// Windows cannot overwrite a running executable. Stage the verified file beside it and
        /// leave a hidden helper to swap it in once this process is gone.
        pub fn install_on_exit(&self) {
            let Some(version) = self.ready() else { return };
            if let Err(e) = hand_over(&version) {
                give_up(&version, &e.to_string());
            }
        }
    }
    fn hand_over(version: &str) -> Result<()> {
        let source = staged(version);
        let bytes = fs::read(&source)?;
        verify(
            RELEASE_KEY,
            &bytes,
            &fs::read_to_string(source.with_extension("minisig"))?,
            version,
        )?;
        let target = std::env::current_exe()?;
        let directory = target.parent().context("Executable has no folder")?;
        // Same folder as the target, so the final rename is atomic.
        let stage = directory.join(format!(".mardiq-update-{}.exe", std::process::id()));
        fs::write(&stage, &bytes).with_context(|| {
            format!(
                "Mardiq {version} could not be installed: {} is not writable",
                directory.display()
            )
        })?;
        let hash: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect();
        let helper = Command::new(system(r"WindowsPowerShell\v1.0\powershell.exe")?)
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden"])
            .args(["-Command", HELPER])
            .env("MARDIQ_UPDATE_TARGET", &target)
            .env("MARDIQ_UPDATE_STAGE", &stage)
            .env("MARDIQ_UPDATE_HASH", hash)
            .env("MARDIQ_UPDATE_VERSION", version)
            .env("MARDIQ_UPDATE_PID", std::process::id().to_string())
            .env("MARDIQ_UPDATE_ERROR", error_file())
            .creation_flags(HIDDEN)
            .spawn();
        if let Err(e) = helper {
            let _ = fs::remove_file(stage);
            bail!(e);
        }
        Ok(())
    }
    // Paths arrive through the environment, never through the command text. If another copy of
    // the same executable is still open, the helper leaves quietly; the verified download stays
    // in the profile and the next instance to close tries again.
    const HELPER: &str = r#"
$ErrorActionPreference = 'Stop'
try {
  Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class MardiqUpdater { [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)] public static extern bool MoveFileEx(string source, string destination, uint flags); }'
  Wait-Process -Id ([int]$env:MARDIQ_UPDATE_PID) -ErrorAction SilentlyContinue
  if (Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $env:MARDIQ_UPDATE_TARGET }) {
    Remove-Item -LiteralPath $env:MARDIQ_UPDATE_STAGE -Force -ErrorAction SilentlyContinue
    exit
  }
  if ((Get-FileHash -LiteralPath $env:MARDIQ_UPDATE_STAGE -Algorithm SHA256).Hash -ne $env:MARDIQ_UPDATE_HASH) { throw 'Update file changed' }
  $replaced = $false
  $lastError = 0
  for ($attempt = 0; $attempt -lt 20; $attempt++) {
    if ([MardiqUpdater]::MoveFileEx($env:MARDIQ_UPDATE_STAGE, $env:MARDIQ_UPDATE_TARGET, 9)) { $replaced = $true; break }
    $lastError = [Runtime.InteropServices.Marshal]::GetLastWin32Error()
    Start-Sleep -Milliseconds 250
  }
  if (-not $replaced) { throw "Could not replace Mardiq: $([ComponentModel.Win32Exception]::new($lastError).Message)" }
  $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Mardiq'
  $installed = (Get-ItemProperty -LiteralPath $key -ErrorAction SilentlyContinue).InstallLocation
  if ($installed -and ((Join-Path $installed 'mardiq.exe') -eq $env:MARDIQ_UPDATE_TARGET)) {
    Set-ItemProperty -LiteralPath $key -Name DisplayVersion -Value $env:MARDIQ_UPDATE_VERSION
  }
} catch {
  $message = $_.Exception.Message
  Remove-Item -LiteralPath $env:MARDIQ_UPDATE_STAGE -Force -ErrorAction SilentlyContinue
  if ($env:MARDIQ_UPDATE_ERROR) { Set-Content -LiteralPath $env:MARDIQ_UPDATE_ERROR -Value $message -ErrorAction SilentlyContinue }
}
"#;
}

#[cfg(test)]
mod tests {
    use super::*;
    // Made with scripts/release-sign.mjs and a throwaway key.
    const KEY: &str = "RWSuynUxjMdmfZn3j4M0QLQiqRtyyAtI4FjwyCRNV2LJCmtWKUS4ZnEx";
    const SIGNATURE: &str = "untrusted comment: Mardiq release signature\nRUSuynUxjMdmfXfasXoQZM35eE9Q209nroamrDosxWzHgUcUKV7YNDMhKeZpzk9Xm+QUX0hiFCk4LPlKqUtPPnYMvrXFa+vq4wE=\ntrusted comment: version:9.9.9 file:mardiq.exe\nlttE4PV3jjjlI7COY+2e4bUKMgg9H/hgJUpfb64Xnu949k7Ee13qucdQmLL666O1N76+yu/5UD4UwnBhRtOBDw==\n";
    #[test]
    fn accepts_only_the_signed_file_for_its_own_version() {
        let file = b"mardiq test payload";
        verify(KEY, file, SIGNATURE, "9.9.9").unwrap();
        assert!(verify(KEY, b"mardiq test payloae", SIGNATURE, "9.9.9").is_err());
        assert!(verify(KEY, file, SIGNATURE, "9.9.10").is_err());
        assert!(verify(RELEASE_KEY, file, SIGNATURE, "9.9.9").is_err());
        // A comment swapped after signing breaks the second signature.
        let relabelled = SIGNATURE.replace("version:9.9.9", "version:9.9.8");
        assert!(verify(KEY, file, &relabelled, "9.9.8").is_err());
        PublicKey::from_base64(RELEASE_KEY).unwrap();
    }
    #[test]
    fn compares_versions_numerically_and_rejects_anything_else() {
        assert!(newer("999.0.0") && !newer(VERSION) && !newer("0.0.9"));
        assert_eq!(number("0.10.2"), Some([0, 10, 2]));
        assert!(number("0.2.10") > number("0.2.9"));
        for odd in [
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "+1.2.3",
            "..\\1.2.3",
            "1.2.3-rc1",
            "",
        ] {
            assert_eq!(number(odd), None, "{odd}");
            assert!(!newer(odd));
        }
        let m: Manifest = serde_json::from_str(
            r#"{"version":"1.2.3","url":"https://example.invalid/mardiq.exe","signature":"s"}"#,
        )
        .unwrap();
        assert_eq!((m.version.as_str(), m.signature.as_str()), ("1.2.3", "s"));
        assert!(m.url.starts_with("https://"));
    }
}
