//! In-app auto-update for rmdv.
//!
//! Flow on macOS and Linux:
//!  1. On launch and every few hours after, [`check`] queries the GitHub
//!     Releases `latest.json` manifest.
//!  2. If a newer version exists, rmdv downloads the matching artifact in the
//!     background and verifies its SHA-256 against the manifest.
//!  3. A toast/banner invites the user to install. On confirm, [`apply`]
//!     self-replaces the running app bundle/binary and relaunches.
//!
//! On Windows rmdv only says that there is a newer version and links to its
//! installer.

use anyhow::{anyhow, bail, Context, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Manifest published alongside each GitHub release (`latest.json`).
#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub notes_url: Option<String>,
    pub platforms: std::collections::HashMap<String, PlatformEntry>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlatformEntry {
    pub url: String,
    pub sha256: String,
}

/// Result of a successful update check + download: the verified artifact is on
/// disk and ready for [`apply`].
#[derive(Debug, Clone)]
pub struct ReadyUpdate {
    pub version: String,
    pub notes_url: Option<String>,
    /// Path to the verified, downloaded artifact (`.app.tar.gz` on macOS,
    /// `.AppImage` on Linux).
    pub artifact: PathBuf,
    /// Expected SHA-256 of the artifact; re-checked from disk in [`apply`]
    /// since the staged file sits in a world-writable temp dir.
    pub sha256: String,
}

/// What a check found.
#[derive(Debug, Clone)]
pub enum Outcome {
    UpToDate,
    /// Downloaded and verified; [`apply`] can install it.
    Ready(ReadyUpdate),
    /// There is a newer version, but this copy cannot replace itself: it was
    /// built with Cargo, it sits where this user cannot write (a disk image,
    /// another account's folder), or it runs on Windows.
    Elsewhere {
        version: String,
        url: String,
        /// Whether this is a packaged app rather than a Cargo build.
        packaged: bool,
    },
}

/// Time between checks while the app stays open.
pub const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// Time to the next check after one failed, such as a launch without network.
pub const RETRY_AFTER: Duration = Duration::from_secs(30 * 60);

/// Where a person downloads rmdv by hand.
pub const RELEASES_URL: &str = "https://github.com/minchenlee/rmdv/releases/latest";

/// What each version brings, newest first, in plain words and pictures.
pub const CHANGELOG_URL: &str = "https://rmdv.mclee.dev/changelog/";

/// Manifest URL. Points at the `latest.json` asset on the newest GitHub
/// release. The `latest` redirect resolves to whatever tag is most recent.
const MANIFEST_URL: &str =
    "https://github.com/minchenlee/rmdv/releases/latest/download/latest.json";

/// Artifact URLs from the manifest must live under this repo's release
/// downloads — a tampered manifest must not be able to point elsewhere.
const ARTIFACT_URL_PREFIX: &str = "https://github.com/minchenlee/rmdv/releases/download/";

/// Refuse artifacts larger than this; release bundles are tens of MB.
const MAX_ARTIFACT_BYTES: u64 = 200 * 1024 * 1024;

/// The `platforms` key for the current OS + arch, matching the keys the
/// release workflow writes. Returns `None` on systems without a release, which
/// disables update checks entirely.
fn platform_key() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("darwin-aarch64"),
        ("macos", "x86_64") => Some("darwin-x86_64"),
        ("linux", "x86_64") => Some("linux-x86_64"),
        ("windows", "x86_64") => Some("windows-x86_64"),
        _ => None,
    }
}

/// Compare two semver-ish strings (`x.y.z`). Returns true if `remote` is
/// strictly newer than `current`. Non-numeric/garbage segments sort as 0.
fn is_newer(remote: &str, current: &str) -> bool {
    fn parts(v: &str) -> Vec<u64> {
        v.trim_start_matches('v')
            .split('.')
            .map(|s| s.trim().parse().unwrap_or(0))
            .collect()
    }
    let (r, c) = (parts(remote), parts(current));
    for i in 0..r.len().max(c.len()) {
        let rv = r.get(i).copied().unwrap_or(0);
        let cv = c.get(i).copied().unwrap_or(0);
        if rv != cv {
            return rv > cv;
        }
    }
    false
}

/// Check for an update and, if one exists and this copy can install it,
/// download and verify it. `None` when no check was made: offline mode, or a
/// system without a release.
pub async fn check() -> Result<Option<Outcome>> {
    if crate::net::is_offline() {
        return Ok(None);
    }
    let Some(key) = platform_key() else {
        return Ok(None);
    };
    let current = env!("CARGO_PKG_VERSION");

    let client = reqwest::Client::builder()
        .user_agent(concat!("rmdv/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .build()?;

    let manifest_bytes = client
        .get(MANIFEST_URL)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .context("fetch manifest")?
        .error_for_status()
        .context("manifest status")?
        .bytes()
        .await
        .context("read manifest body")?;
    let manifest: Manifest = serde_json::from_slice(&manifest_bytes).context("parse manifest")?;

    if !is_newer(&manifest.version, current) {
        return Ok(Some(Outcome::UpToDate));
    }
    if cfg!(windows) {
        let exe = std::env::current_exe().unwrap_or_default();
        return Ok(Some(on_windows(&manifest, key, &exe)));
    }
    let target = install_target();
    if !target.as_deref().is_some_and(is_replaceable) {
        return Ok(Some(Outcome::Elsewhere {
            version: manifest.version,
            url: RELEASES_URL.to_string(),
            packaged: target.is_some(),
        }));
    }
    let entry = manifest
        .platforms
        .get(key)
        .ok_or_else(|| anyhow!("no artifact for platform {key}"))?
        .clone();
    if !entry.url.starts_with(ARTIFACT_URL_PREFIX) {
        bail!("artifact url outside release downloads: {}", entry.url);
    }

    let artifact = staged_path(&entry.url, &manifest.version)?;
    // An update put off with "Later" is still there from the last check.
    let staged = match tokio::fs::read(&artifact).await {
        Ok(bytes) => verify_sha256(&bytes, &entry.sha256).is_ok(),
        Err(_) => false,
    };
    if !staged {
        let bytes = download(&client, &entry).await?;
        tokio::fs::write(&artifact, &bytes)
            .await
            .context("write staged artifact")?;
    }

    Ok(Some(Outcome::Ready(ReadyUpdate {
        version: manifest.version,
        notes_url: manifest.notes_url,
        artifact,
        sha256: entry.sha256,
    })))
}

/// What the newer version in `manifest` means for the copy at `exe`. A
/// release can come without its Windows installer; then there is nothing to
/// tell yet.
fn on_windows(manifest: &Manifest, key: &str, exe: &Path) -> Outcome {
    if !manifest.platforms.contains_key(key) {
        return Outcome::UpToDate;
    }
    Outcome::Elsewhere {
        version: manifest.version.clone(),
        url: RELEASES_URL.to_string(),
        packaged: !built_with_cargo(exe),
    }
}

/// Whether `exe` is where `cargo build` or `cargo install` puts it.
fn built_with_cargo(exe: &Path) -> bool {
    let has = |level: usize, name: &str| {
        exe.ancestors()
            .nth(level)
            .is_some_and(|dir| dir.join(name).exists())
    };
    has(1, ".cargo-lock") || has(2, ".crates.toml")
}

/// The artifact's bytes, checked against the manifest.
async fn download(client: &reqwest::Client, entry: &PlatformEntry) -> Result<Vec<u8>> {
    let resp = client
        .get(&entry.url)
        .timeout(Duration::from_secs(300))
        .send()
        .await
        .context("download artifact")?
        .error_for_status()
        .context("artifact status")?;
    if resp
        .content_length()
        .is_some_and(|len| len > MAX_ARTIFACT_BYTES)
    {
        bail!("artifact too large");
    }
    let bytes = resp.bytes().await.context("read artifact body")?;
    if bytes.len() as u64 > MAX_ARTIFACT_BYTES {
        bail!("artifact too large");
    }

    verify_sha256(&bytes, &entry.sha256)?;
    Ok(bytes.into())
}

fn verify_sha256(bytes: &[u8], expected_hex: &str) -> Result<()> {
    let actual = sha256_hex(bytes);
    if !actual.eq_ignore_ascii_case(expected_hex.trim()) {
        bail!("sha256 mismatch: expected {expected_hex}, got {actual}");
    }
    Ok(())
}

/// Minimal SHA-256 (FIPS 180-4). Avoids pulling a crypto crate for a single
/// integrity check.
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ ((!v[4]) & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

/// Where to stage a downloaded artifact. Uses the OS temp dir + a versioned
/// filename so re-downloads overwrite cleanly.
fn staged_path(url: &str, version: &str) -> Result<PathBuf> {
    // Both pieces come from the remote manifest — strip anything that could
    // escape the temp dir or smuggle path separators.
    fn sanitize(s: &str) -> String {
        s.chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
            .collect()
    }
    let name = url
        .rsplit('/')
        .next()
        .map(sanitize)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "rmdv-update".into());
    Ok(std::env::temp_dir().join(format!("rmdv-{}-{name}", sanitize(version))))
}

/// The packaged app this process runs from, which an update replaces: the
/// `.app` bundle on macOS, the `.AppImage` file on Linux. `None` for a build
/// that was not packaged.
fn install_target() -> Option<PathBuf> {
    match std::env::consts::OS {
        // …/rmdv.app/Contents/MacOS/rmdv: ascend to the `.app`.
        "macos" => std::env::current_exe()
            .ok()?
            .ancestors()
            .find(|p| p.extension().is_some_and(|e| e == "app"))
            .map(Path::to_path_buf),
        // An AppImage runs from a read-only mount in the temp dir, so
        // `current_exe` is not the file to replace; its runtime names it.
        "linux" => appimage_target(std::env::var_os("APPIMAGE").map(PathBuf::from)),
        _ => None,
    }
}

fn appimage_target(appimage: Option<PathBuf>) -> Option<PathBuf> {
    // `~/.local/bin/rmdv` may be a link to it; the image itself is replaced.
    std::fs::canonicalize(appimage?)
        .ok()
        .filter(|p| p.is_file())
}

/// Whether this user may put another file in `target`'s place.
#[cfg(unix)]
fn is_replaceable(target: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Some(Ok(folder)) = target
        .parent()
        .map(|p| std::ffi::CString::new(p.as_os_str().as_bytes()))
    else {
        return false;
    };
    // SAFETY: `folder` is a NUL-terminated string that outlives the call.
    unsafe { libc::access(folder.as_ptr(), libc::W_OK) == 0 }
}

#[cfg(not(unix))]
fn is_replaceable(_target: &Path) -> bool {
    false
}

/// Apply a downloaded update in place, then relaunch the new build.
///
/// macOS: extract the `.app.tar.gz`, check its signature, copy it over the
/// currently running `.app` bundle, then `open` the replacement.
///
/// Linux: put the verified `.AppImage` in the place of the running one and
/// re-exec it.
///
/// Returns only on failure; the running app is then left in place and the
/// caller surfaces the error.
pub fn apply(ready: &ReadyUpdate) -> Result<()> {
    // Re-verify from disk: the staged file lives in a world-writable temp dir
    // and could have been swapped since the in-memory check at download time.
    let bytes = std::fs::read(&ready.artifact).context("read staged artifact")?;
    verify_sha256(&bytes, &ready.sha256)?;

    let target = install_target().ok_or_else(|| anyhow!("not running from a packaged app"))?;
    match std::env::consts::OS {
        "macos" => {
            drop(bytes);
            replace_bundle(&ready.artifact, &target)?;
            // Relaunch the freshly installed bundle, then exit this process.
            std::process::Command::new("open")
                .arg(&target)
                .spawn()
                .context("relaunch new bundle")?;
            std::process::exit(0);
        }
        "linux" => {
            replace_appimage(&bytes, &target)?;
            let _ = std::fs::remove_file(&ready.artifact);
            relaunch(&target)
        }
        other => bail!("self-update unsupported on {other}"),
    }
}

fn run(command: &mut std::process::Command, what: &str) -> Result<()> {
    let output = command.output().with_context(|| format!("start {what}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        bail!("{what} failed: {}", detail.trim());
    }
    Ok(())
}

fn replace_bundle(tarball: &Path, target: &Path) -> Result<()> {
    let staging = std::env::temp_dir().join(format!("rmdv-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).context("create extract dir")?;
    let result = extract_bundle(tarball, &staging).and_then(|new_app| {
        // A bundle macOS would refuse to open must not replace a working one.
        run(
            std::process::Command::new("codesign")
                .args(["--verify", "--deep", "--strict"])
                .arg(&new_app),
            "signature check",
        )?;
        // ditto preserves the signed bundle's structure and xattrs, so
        // Gatekeeper accepts the copy.
        swap_in(target, |target| {
            run(
                std::process::Command::new("ditto")
                    .arg(&new_app)
                    .arg(target),
                "copy",
            )
        })
    });
    let _ = std::fs::remove_dir_all(&staging);
    result
}

fn extract_bundle(tarball: &Path, staging: &Path) -> Result<PathBuf> {
    run(
        std::process::Command::new("tar")
            .arg("-xzf")
            .arg(tarball)
            .arg("-C")
            .arg(staging),
        "extraction",
    )?;
    std::fs::read_dir(staging)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .ok_or_else(|| anyhow!("no .app in update archive"))
}

/// Move the bundle at `target` aside, let `install` put the new one there,
/// and move the old one back if that fails for any reason.
fn swap_in(target: &Path, install: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let backup = target.with_extension("app.old");
    let _ = std::fs::remove_dir_all(&backup);
    std::fs::rename(target, &backup).context("move current bundle aside")?;
    if let Err(error) = install(target) {
        let _ = std::fs::remove_dir_all(target);
        std::fs::rename(&backup, target).context("restore the previous version")?;
        return Err(error.context("the previous version was kept"));
    }
    let _ = std::fs::remove_dir_all(&backup);
    Ok(())
}

/// Put `bytes` in the place of the AppImage at `target`, executable. The
/// running image keeps its open file, so a rename over it is safe.
fn replace_appimage(bytes: &[u8], target: &Path) -> Result<()> {
    crate::fs_atomic::write_atomic_with(target, bytes, |file| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o755))?;
        }
        #[cfg(not(unix))]
        let _ = file;
        Ok(())
    })
    .context("replace the AppImage")
}

/// Run the new image in place of this process.
fn relaunch(target: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = std::process::Command::new(target).exec();
        bail!("the update is installed, but restarting failed: {err}");
    }
    #[cfg(not(unix))]
    bail!("cannot relaunch {}", target.display());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_is_told_of_a_release_that_has_an_installer() {
        let dir = std::env::temp_dir().join(format!("rmdv-update-windows-{}", std::process::id()));
        let (app, target) = (dir.join("app"), dir.join("target/release"));
        for dir in [&app, &target] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(target.join(".cargo-lock"), "").unwrap();
        let manifest = |key: &str| -> Manifest {
            serde_json::from_str(&format!(
                r#"{{"version":"9.0.0","platforms":{{"{key}":{{"url":"u","sha256":"s"}}}}}}"#
            ))
            .unwrap()
        };
        let told = |key: &str, dir: &Path| {
            on_windows(&manifest(key), "windows-x86_64", &dir.join("rmdv.exe"))
        };
        let packaged = |outcome| match outcome {
            Outcome::Elsewhere {
                version, packaged, ..
            } => Some((version, packaged)),
            _ => None,
        };
        let nine = || "9.0.0".to_string();
        assert_eq!(packaged(told("windows-x86_64", &app)), Some((nine(), true)));
        assert_eq!(
            packaged(told("windows-x86_64", &target)),
            Some((nine(), false))
        );
        assert!(matches!(told("linux-x86_64", &app), Outcome::UpToDate));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rmdv-update-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::canonicalize(dir).unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn an_appimage_update_replaces_the_image_and_not_its_link() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("appimage");
        let image = dir.join("rmdv.AppImage");
        std::fs::write(&image, "old").unwrap();
        let link = dir.join("rmdv");
        std::os::unix::fs::symlink(&image, &link).unwrap();

        assert_eq!(appimage_target(None), None, "a Cargo build");
        assert_eq!(appimage_target(Some(dir.join("gone"))), None);
        let target = appimage_target(Some(link.clone())).unwrap();
        assert_eq!(target, image);
        assert!(is_replaceable(&target));

        replace_appimage(b"new", &target).unwrap();
        assert_eq!(std::fs::read(&link).unwrap(), b"new");
        let mode = std::fs::metadata(&image).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_install_brings_the_old_bundle_back() {
        let dir = scratch("swap");
        let app = dir.join("rmdv.app");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join("version"), "old").unwrap();

        let failed = swap_in(&app, |target| {
            // Half a copy, then the disk is full.
            std::fs::create_dir_all(target)?;
            std::fs::write(target.join("version"), "ne")?;
            bail!("disk full")
        });
        assert!(failed.is_err());
        assert_eq!(std::fs::read(app.join("version")).unwrap(), b"old");

        swap_in(&app, |target| {
            std::fs::create_dir_all(target)?;
            Ok(std::fs::write(target.join("version"), "new")?)
        })
        .unwrap();
        assert_eq!(std::fs::read(app.join("version")).unwrap(), b"new");
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            1,
            "no backup left"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn version_compare() {
        assert!(is_newer("0.3.0", "0.2.0"));
        assert!(is_newer("v0.2.1", "0.2.0"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
    }
}
