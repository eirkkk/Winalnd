//! Runtime readiness classification and completion markers for the
//! supported Ubuntu/Kali guests.  Rootfs provisioning (download,
//! extraction, package setup) is owned by the Android layer
//! (setup_ubuntu.sh / setup_kali.sh); this module only validates guest
//! layout and provenance markers, and writes the final `READY_MARKER`
//! after all required guest configuration has succeeded.

use serde::Deserialize;
use std::{
    fs,
    io::{self, Write},
    path::Path,
    time::Duration,
};

pub const IMAGE_MARKER: &str = "etc/winland-runtime-version";
pub const READY_MARKER: &str = ".winland-runtime-complete";
/// Marker for an extracted, validated image that is not yet a usable Winland
/// installation.  It is intentionally different from `READY_MARKER` so a
/// process death after extraction cannot make Plasma boot early.
pub const IMAGE_READY_MARKER: &str = ".winland-runtime-image-ready";
const INSTALLATION_MARKER: &str = "winland-installation-v1";
/// A body read that stalls this long is a dead connection, not a slow one.
/// reqwest's blocking timeout applies per read, so this never caps the
/// length of a whole download on a slow link.
pub const DOWNLOAD_STALL_TIMEOUT: Duration = Duration::from_secs(30);

/// Context marking a download that failed because the network went away
/// (Wi-Fi dropped, Android cut a backgrounded app off). Setup waits these
/// out instead of failing: the user should never have to tap Retry for them.
#[derive(Debug)]
pub struct WaitingForNetwork;

impl std::fmt::Display for WaitingForNetwork {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Waiting for a network connection")
    }
}

impl std::error::Error for WaitingForNetwork {}

/// Whether a download error is a lost or missing connection that clears up
/// by itself, as opposed to a bad server response or local failure.
pub fn is_transient_network_error(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        if let Some(error) = cause.downcast_ref::<reqwest::Error>() {
            return error.is_connect()
                || error.is_timeout()
                || error.is_request()
                || error.is_body()
                || error.status().is_some_and(|status| {
                    status.is_server_error() || status == reqwest::StatusCode::TOO_MANY_REQUESTS
                });
        }
        if let Some(error) = cause.downcast_ref::<io::Error>() {
            return matches!(
                error.kind(),
                io::ErrorKind::ConnectionReset
                    | io::ErrorKind::ConnectionAborted
                    | io::ErrorKind::ConnectionRefused
                    | io::ErrorKind::NotConnected
                    | io::ErrorKind::TimedOut
                    | io::ErrorKind::BrokenPipe
                    | io::ErrorKind::UnexpectedEof
            ) || matches!(error.raw_os_error(), Some(100..=113));
        }
        false
    })
}

/// Tag a download error so callers can tell "offline" from "broken".
pub fn tag_network_error(error: anyhow::Error) -> anyhow::Error {
    if is_transient_network_error(&error) {
        error.context(WaitingForNetwork)
    } else {
        error
    }
}

/// Seconds to wait before the next try while offline: quick at first so a
/// brief drop costs nothing, then a steady 15 s.
pub fn offline_backoff(waits: u32) -> Duration {
    Duration::from_secs(match waits {
        0 | 1 => 1,
        2 => 2,
        3 => 4,
        4 => 8,
        _ => 15,
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProvisioningPhase {
    Idle,
    Preparing,
    Downloading,
    Verifying,
    Extracting,
    Promoting,
    Configuring,
    Finalising,
    Complete,
    Failed,
}

impl ProvisioningPhase {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Preparing => "Preparing",
            Self::Downloading => "Downloading Debian",
            Self::Verifying => "Verifying",
            Self::Extracting => "Extracting",
            Self::Promoting => "Promoting",
            Self::Configuring => "Configuring Winland",
            Self::Finalising => "Finalising",
            Self::Complete => "Complete",
            Self::Failed => "Failed",
        }
    }
}

/// The only progress payload shared by native provisioning and the UI bridge.
/// `progress` is never 100 until the durable installation marker has been
/// written and revalidated by the setup owner.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProvisioningSnapshot {
    pub phase: ProvisioningPhase,
    pub progress: u16,
    pub message: String,
    pub error: Option<String>,
}

impl ProvisioningSnapshot {
    pub fn update(phase: ProvisioningPhase, progress: u16, message: impl Into<String>) -> Self {
        Self {
            phase,
            progress: progress.min(99),
            message: message.into(),
            error: None,
        }
    }

    pub fn failed(message: impl Into<String>) -> Self {
        let message = message.into();
        Self {
            phase: ProvisioningPhase::Failed,
            progress: 0,
            error: Some(message.clone()),
            message,
        }
    }

    pub fn complete(message: impl Into<String>) -> Self {
        Self {
            phase: ProvisioningPhase::Complete,
            progress: 100,
            message: message.into(),
            error: None,
        }
    }
}

/// Process-local operation policy used by the Android coordinator and host
/// tests. It makes duplicate Begin taps attach to the existing operation and
/// makes retry the only transition out of a failed operation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InstallOperationState {
    Idle,
    Running,
    Failed,
    Complete,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InstallStart {
    Start,
    Attach,
    Noop,
}

pub fn begin_installation(state: &mut InstallOperationState) -> InstallStart {
    match *state {
        InstallOperationState::Idle | InstallOperationState::Failed => {
            *state = InstallOperationState::Running;
            InstallStart::Start
        }
        InstallOperationState::Running => InstallStart::Attach,
        InstallOperationState::Complete => InstallStart::Noop,
    }
}

#[derive(Debug, Deserialize)]
pub struct RuntimeArtifact {
    pub version: String,
    pub sha256: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CompletionMarkerKind {
    Legacy,
    Installation,
}

/// Runtime ownership and readiness classification used by promotion and
/// recovery.  A valid Debian layout alone is deliberately not enough to
/// enter a recovery slot: it has to carry Winland provenance as well.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuntimeClassification {
    /// The named runtime path is not present.
    Absent,
    /// A compatible Debian runtime with the final three-line Winland marker.
    BootableWinland,
    /// A compatible Debian runtime with Winland's older two-line marker.
    LegacyWinland,
    /// A layout validated against the exact pinned image identity, but with
    /// no final installation completion marker yet.
    ValidatedImageOnly,
    /// A structurally valid Debian tree without accepted Winland provenance.
    Unknown,
    /// Missing required layout or otherwise invalid runtime contents.
    Invalid,
}

impl RuntimeClassification {
    /// A runtime in this set is proven Winland-owned and is safe to use as a
    /// recovery point for replacing another proven recovery runtime.
    pub const fn is_trusted_recovery(self) -> bool {
        matches!(self, Self::BootableWinland | Self::LegacyWinland)
    }

    /// An exact image marker or a completion marker proves that the tree is
    /// Winland-owned installation state.  Only the completion-marker variants
    /// are strong enough to replace a user-runtime recovery backup.
    pub const fn is_portal_owned(self) -> bool {
        matches!(
            self,
            Self::BootableWinland | Self::LegacyWinland | Self::ValidatedImageOnly
        )
    }

    pub const fn is_recoverable_installation_state(self) -> bool {
        self.is_portal_owned()
    }
}

impl RuntimeArtifact {
    pub fn production() -> Self {
        // Legacy identity retained for completion-marker compatibility
        // with already-installed guests; the Debian image download it
        // once described was removed with Debian runtime support.
        Self {
            version: "debian13-arm64-2026.10.17.1".to_string(),
            sha256: "33cc5145bf02ef26f60a6901d5dc358ddff62a2db0b16535ac4a8ecc35d75332".to_string(),
        }
    }

    fn identity(&self) -> String {
        format!("{}\n{}\n", self.version, self.sha256)
    }

    /// Validate a guest layout. Winland supports Winland's Debian 13 runtime
    /// and the Ubuntu 26.04 (resolute) base provisioned by setup_ubuntu.sh;
    /// both use the same multiarch layout and the same session scripts.
    fn validate_layout(root: &Path) -> anyhow::Result<()> {
        let os = fs::read_to_string(root.join("usr/lib/os-release"))?;
        let ubuntu = os.lines().any(|l| l == "ID=ubuntu")
            && os
                .lines()
                .any(|l| l == "VERSION_ID=\"26.04\"" || l == "VERSION_ID=26.04");
        // Kali carries the same KDE session stack provisioned by
        // setup_kali.sh (kde-plasma-desktop + Anland KWin), so it validates
        // against the same required-file list below.
        let kali = os.lines().any(|l| l == "ID=kali");
        anyhow::ensure!(ubuntu || kali, "Expected Ubuntu 26.04 or Kali");
        for path in [
            "usr/bin/dpkg",
            "usr/bin/apt",
            "usr/bin/bash",
            "usr/bin/kwin_wayland",
            "usr/bin/plasmashell",
            "usr/bin/python3",
            "var/lib/dpkg/status",
        ] {
            anyhow::ensure!(root.join(path).is_file(), "Runtime missing {path}");
        }
        anyhow::ensure!(
            !root.join("usr/bin/pacman").exists(),
            "Unexpected package manager in runtime"
        );
        Ok(())
    }

    /// Validate an extracted archive against this exact release artifact.
    pub fn validate_image(&self, root: &Path) -> anyhow::Result<()> {
        anyhow::ensure!(
            fs::read_to_string(root.join(IMAGE_MARKER))?.trim() == self.version,
            "Runtime artifact version mismatch"
        );
        Self::validate_layout(root)
    }

    fn read_completion_marker(
        root: &Path,
    ) -> anyhow::Result<(String, String, CompletionMarkerKind)> {
        let marker = fs::read_to_string(root.join(READY_MARKER))?;
        let lines: Vec<_> = marker.lines().map(str::trim).collect();
        anyhow::ensure!(
            lines.len() == 2 || lines.len() == 3,
            "Runtime completion marker has an invalid shape"
        );
        let version = lines.first().copied().unwrap_or_default();
        let digest = lines.get(1).copied().unwrap_or_default();
        anyhow::ensure!(
            !version.is_empty(),
            "Runtime completion marker has no version"
        );
        anyhow::ensure!(
            digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()),
            "Runtime completion marker has no SHA-256 identity"
        );
        let kind = match lines.get(2).copied() {
            None => CompletionMarkerKind::Legacy,
            Some(INSTALLATION_MARKER) => CompletionMarkerKind::Installation,
            Some(_) => anyhow::bail!("Runtime completion marker has an unknown format"),
        };
        Ok((version.to_string(), digest.to_string(), kind))
    }

    fn validate_installation_marker(root: &Path) -> anyhow::Result<()> {
        let (_, _, kind) = Self::read_completion_marker(root)?;
        anyhow::ensure!(
            kind == CompletionMarkerKind::Installation,
            "Runtime installation marker is from an older incomplete setup"
        );
        Ok(())
    }

    fn is_legacy_runtime(&self, root: &Path) -> bool {
        matches!(
            Self::read_completion_marker(root),
            Ok((_, _, CompletionMarkerKind::Legacy))
        ) && Self::validate_layout(root).is_ok()
    }

    /// Older Winland releases used a two-line completion marker. Treat a
    /// structurally valid one as an already-owned runtime so the setup owner
    /// can migrate it in place without downloading or replacing user data.
    pub fn is_legacy_complete(&self, root: &Path) -> bool {
        self.is_legacy_runtime(root)
    }

    /// Validate a persistent Debian 13 runtime whose required setup stages
    /// have completed. The marker's third line is the durable distinction
    /// between a usable Winland installation and an old/image-only marker.
    pub fn validate_compatible(&self, root: &Path) -> anyhow::Result<()> {
        Self::validate_installation_marker(root)?;
        Self::validate_layout(root)
    }

    pub fn is_bootable(&self, root: &Path) -> bool {
        self.validate_compatible(root).is_ok()
    }

    /// Whether this exact artifact is fully extracted and safe to promote.
    /// This does not mean that Winland setup is complete.
    pub fn is_image_ready(&self, root: &Path) -> bool {
        fs::read_to_string(root.join(IMAGE_READY_MARKER)).ok().as_deref()
            == Some(self.identity().as_str())
            && self.validate_image(root).is_ok()
    }

    /// Classify a runtime without inferring Winland ownership from Debian
    /// binaries alone.  The exact image marker is sufficient for disposable
    /// installation state; a completion marker is required for a trusted
    /// recovery root.
    pub fn classify_runtime(&self, root: &Path) -> RuntimeClassification {
        if !path_exists(root) {
            return RuntimeClassification::Absent;
        }
        if self.is_bootable(root) {
            return RuntimeClassification::BootableWinland;
        }
        if self.is_legacy_runtime(root) {
            return RuntimeClassification::LegacyWinland;
        }
        if self.is_image_ready(root) {
            return RuntimeClassification::ValidatedImageOnly;
        }
        if Self::validate_layout(root).is_ok() {
            RuntimeClassification::Unknown
        } else {
            RuntimeClassification::Invalid
        }
    }

    /// Kept as the image-stage compatibility name used by existing callers.
    /// It intentionally does not imply a bootable Winland installation.
    pub fn is_ready(&self, root: &Path) -> bool {
        self.is_image_ready(root)
    }

    /// Write the final installation truth only after all required setup work
    /// has completed. It is idempotent and upgrades the old two-line marker
    /// without changing the mutable runtime tree.
    pub fn mark_installation_complete(&self, root: &Path) -> anyhow::Result<()> {
        if self.is_bootable(root) {
            return Ok(());
        }

        let identity = if self.is_image_ready(root) {
            self.identity()
        } else if self.is_legacy_runtime(root) {
            let (version, digest, _) = Self::read_completion_marker(root)?;
            format!("{version}\n{digest}\n")
        } else {
            anyhow::bail!(
                "Cannot mark Winland installed: the validated Debian image is unavailable"
            );
        };

        let mut marker = identity;
        marker.push_str(INSTALLATION_MARKER);
        marker.push('\n');
        write_atomic(&root.join(READY_MARKER), marker.as_bytes())?;
        self.validate_compatible(root)?;
        Ok(())
    }

}

/// Validate a download's framing before writing to a partial file. A ranged
/// response returns its exclusive end. A full response always starts at zero.
pub(crate) fn download_response_end(
    response: &reqwest::blocking::Response,
    offset: u64,
    expected_size: u64,
) -> anyhow::Result<Option<u64>> {
    let status = response.status();
    if status == reqwest::StatusCode::OK {
        anyhow::ensure!(
            response
                .content_length()
                .is_none_or(|length| length <= expected_size),
            "Download response exceeds the expected size"
        );
        return Ok(None);
    }
    anyhow::ensure!(
        offset > 0 && status == reqwest::StatusCode::PARTIAL_CONTENT,
        "Unexpected download response status {status}"
    );
    let (start, end, total) = response
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|value| value.to_str().ok())
        .and_then(parse_content_range)
        .ok_or_else(|| anyhow::anyhow!("Server returned no valid Content-Range"))?;
    anyhow::ensure!(
        start == offset && total == expected_size && end >= start && end < total,
        "Server returned an invalid download range"
    );
    anyhow::ensure!(
        response
            .content_length()
            .is_none_or(|length| length == end - start + 1),
        "Server Content-Length disagrees with Content-Range"
    );
    Ok(Some(end + 1))
}

fn parse_content_range(value: &str) -> Option<(u64, u64, u64)> {
    let value = value.trim();
    let value = value.strip_prefix("bytes ")?;
    let (range, total) = value.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    Some((start.parse().ok()?, end.parse().ok()?, total.parse().ok()?))
}

fn path_exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

fn sync_directory(directory: &Path) -> anyhow::Result<()> {
    #[cfg(unix)]
    {
        fs::File::open(directory)?.sync_all()?;
    }
    #[cfg(not(unix))]
    {
        let _ = directory;
    }
    Ok(())
}

/// Persist the directory entry containing path. Android/Linux use a real
/// directory fsync; Windows has no portable equivalent for this host-side
/// test path, so the helper is deliberately a no-op there.
fn sync_parent_directory(path: &Path) -> anyhow::Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    sync_directory(parent)
}

fn rename_synced(from: &Path, to: &Path) -> anyhow::Result<()> {
    fs::rename(from, to)?;
    sync_parent_directory(from)?;
    sync_parent_directory(to)?;
    Ok(())
}

fn remove_path_synced(path: &Path) -> anyhow::Result<()> {
    if !path_exists(path) {
        return Ok(());
    }
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_dir() {
        fs::remove_dir_all(path)?;
    } else {
        fs::remove_file(path)?;
    }
    sync_parent_directory(path)
}

pub(crate) fn write_atomic(path: &Path, contents: &[u8]) -> anyhow::Result<()> {
    write_atomic_with(path, contents, replace_atomic)
}

fn write_atomic_with<F>(
    path: &Path,
    contents: &[u8],
    replace: F,
) -> anyhow::Result<()>
where
    F: FnOnce(&Path, &Path) -> io::Result<()>,
{
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("Path has no parent: {}", path.display()))?;
    fs::create_dir_all(parent)?;
    let name = path
        .file_name()
        .ok_or_else(|| anyhow::anyhow!("Path has no filename: {}", path.display()))?
        .to_string_lossy();
    let temporary = parent.join(format!(".{name}.tmp"));
    let mut file = fs::File::create(&temporary)?;
    file.write_all(contents)?;
    file.sync_all()?;
    // Unix rename replaces the destination as one directory operation. The
    // old marker therefore remains visible if the process dies before this
    // point, and the new marker is the only visible value afterwards. The
    // Windows fallback is isolated because its rename contract differs.
    replace(&temporary, path)?;
    sync_parent_directory(path)?;
    Ok(())
}

#[cfg(not(windows))]
fn replace_atomic(temporary: &Path, destination: &Path) -> io::Result<()> {
    fs::rename(temporary, destination)
}

#[cfg(windows)]
fn replace_atomic(temporary: &Path, destination: &Path) -> io::Result<()> {
    // Windows does not provide the same rename-over-existing behavior used by
    // Android/Linux. This branch is only for host tests and development; the
    // production Android path above never unlinks the old marker first.
    if fs::symlink_metadata(destination).is_ok() {
        fs::remove_file(destination)?;
    }
    fs::rename(temporary, destination)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_legacy_marker_migration_keeps_old_marker_if_replace_is_interrupted() {
        let temp = tempfile::tempdir().unwrap();
        let marker = temp.path().join(READY_MARKER);
        let old = b"debian-v1\n0000000000000000000000000000000000000000000000000000000000000000\n";
        let new = b"debian-v1\n0000000000000000000000000000000000000000000000000000000000000000\nwinland-installation-v1\n";
        fs::write(&marker, old).unwrap();

        let error = write_atomic_with(&marker, new, |_temporary, _destination| {
            Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "fault injected before rename",
            ))
        });
        assert!(error.is_err());
        assert_eq!(fs::read(&marker).unwrap(), old);

        write_atomic(&marker, new).unwrap();
        assert_eq!(fs::read(&marker).unwrap(), new);
        assert!(!path_exists(&temp.path().join(".winland-runtime-complete.tmp")));
    }

    #[cfg(not(windows))]
    #[test]
    fn atomic_marker_is_either_old_or_new_when_post_rename_durability_fails() {
        let temp = tempfile::tempdir().unwrap();
        let marker = temp.path().join(READY_MARKER);
        let old = b"debian-v1\n0000000000000000000000000000000000000000000000000000000000000000\n";
        let new = b"debian-v1\n0000000000000000000000000000000000000000000000000000000000000000\nwinland-installation-v1\n";
        fs::write(&marker, old).unwrap();

        let error = write_atomic_with(&marker, new, |temporary, destination| {
            fs::rename(temporary, destination)?;
            Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "fault injected after atomic replacement",
            ))
        });
        assert!(error.is_err());
        // Once Unix rename has happened, the destination is the complete new
        // marker; there is never a missing-marker interval to observe.
        assert_eq!(fs::read(&marker).unwrap(), new);
    }

    #[test]
    fn parent_directory_sync_is_host_testable() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("marker");
        fs::write(&path, b"durable").unwrap();
        sync_parent_directory(&path).unwrap();
        sync_directory(temp.path()).unwrap();
    }

    #[test]
    fn runtime_classification_requires_portal_provenance() {
        let temp = tempfile::tempdir().unwrap();
        let artifact = RuntimeArtifact::production();
        let root = temp.path().join("rootfs_ubuntu");
        for (path, content) in [
            ("usr/lib/os-release", "ID=ubuntu\nVERSION_ID=\"26.04\"\n"),
            ("usr/bin/dpkg", "binary"),
            ("usr/bin/apt", "binary"),
            ("usr/bin/bash", "binary"),
            ("usr/bin/kwin_wayland", "binary"),
            ("usr/bin/plasmashell", "binary"),
            ("usr/bin/python3", "binary"),
            ("var/lib/dpkg/status", "Package: dpkg\n"),
            (IMAGE_MARKER, artifact.version.as_str()),
        ] {
            let target = root.join(path);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(&target, content).unwrap();
        }

        fs::write(root.join(IMAGE_READY_MARKER), artifact.identity()).unwrap();
        assert_eq!(
            artifact.classify_runtime(&root),
            RuntimeClassification::ValidatedImageOnly
        );

        fs::remove_file(root.join(IMAGE_READY_MARKER)).unwrap();
        assert_eq!(
            artifact.classify_runtime(&root),
            RuntimeClassification::Unknown,
            "an Ubuntu-shaped tree without a Winland marker is not trusted"
        );

        fs::write(
            root.join(READY_MARKER),
            format!("{}\n{}\n", artifact.version, artifact.sha256),
        )
        .unwrap();
        assert_eq!(
            artifact.classify_runtime(&root),
            RuntimeClassification::LegacyWinland
        );

        fs::write(
            root.join(READY_MARKER),
            format!(
                "{}\n{}\n{}\n",
                artifact.version, artifact.sha256, INSTALLATION_MARKER
            ),
        )
        .unwrap();
        assert_eq!(
            artifact.classify_runtime(&root),
            RuntimeClassification::BootableWinland
        );

        fs::remove_file(root.join("usr/bin/apt")).unwrap();
        assert_eq!(
            artifact.classify_runtime(&root),
            RuntimeClassification::Invalid
        );
    }

}
