//! Explicit Blizzard UI source directory, `Interface/AddOns` plus `version.txt`.
//!
//! `WOW_SIM_BLIZZARD_UI_PATH` replaces the profile cache and its provenance checks
//! on every profile. The 12.2 epoch has no CASC sync of its own: without the
//! variable it uses the directory that Mecha exports the client build to.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const UI_PATH_ENV: &str = "WOW_SIM_BLIZZARD_UI_PATH";

/// Root of the explicit UI source. `None`: the profile cache applies.
pub fn root() -> Option<&'static Path> {
    static ROOT: OnceLock<Option<PathBuf>> = OnceLock::new();
    ROOT.get_or_init(|| {
        std::env::var_os(UI_PATH_ENV)
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .or_else(default_root)
            // The GUI launch changes the working directory after argument parsing.
            .map(|path| std::path::absolute(&path).unwrap_or(path))
    })
    .as_deref()
}

#[cfg(feature = "retail-12-2-0")]
fn default_root() -> Option<PathBuf> {
    use crate::client_profile::{CLIENT_BUILD, CLIENT_VERSION};
    let build = format!("{CLIENT_VERSION}.{CLIENT_BUILD}");
    mecha_cache_dir().map(|cache| cache.join("ui").join(build))
}

/// `<cache>` of `docs/ARCHITECTURE.md`: `MECHA_CACHE_DIR`, else `mecha` in the
/// user's cache directory (`%LOCALAPPDATA%`, `~/Library/Caches` or `~/.cache`).
#[cfg(feature = "retail-12-2-0")]
fn mecha_cache_dir() -> Option<PathBuf> {
    std::env::var_os("MECHA_CACHE_DIR")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::cache_dir().map(|cache| cache.join("mecha")))
}

#[cfg(not(feature = "retail-12-2-0"))]
fn default_root() -> Option<PathBuf> {
    None
}

pub fn addons_path() -> Option<PathBuf> {
    root().map(|root| root.join("Interface/AddOns"))
}

/// Check the source before startup.
pub fn validate() -> crate::Result<()> {
    let Some(root) = root() else {
        return Ok(());
    };
    let addons = root.join("Interface/AddOns");
    if !addons.is_dir() {
        return Err(crate::Error::Other(format!(
            "no Blizzard UI at {}; set {UI_PATH_ENV} to a directory with Interface/AddOns and version.txt",
            addons.display()
        )));
    }
    if version().is_none() {
        eprintln!(
            "Blizzard UI: {} is missing or not <version>.<build>; GetBuildInfo reports the compiled build",
            root.join("version.txt").display()
        );
    }
    Ok(())
}

/// Version and build in `version.txt`, for example `("12.2.0", "71601")`.
pub fn version() -> Option<&'static (String, String)> {
    static VERSION: OnceLock<Option<(String, String)>> = OnceLock::new();
    VERSION
        .get_or_init(|| parse_version(&std::fs::read_to_string(root()?.join("version.txt")).ok()?))
        .as_ref()
}

fn parse_version(text: &str) -> Option<(String, String)> {
    let (version, build) = text.trim().rsplit_once('.')?;
    let is_number = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let is_version = version.split('.').count() == 3 && version.split('.').all(is_number);
    (is_version && is_number(build)).then(|| (version.to_owned(), build.to_owned()))
}

/// `<version>.<build>` of the emulated client.
pub fn build_label() -> String {
    match crate::client_profile::client_identity() {
        Ok((version, build)) => format!("{version}.{build}"),
        Err(error) => format!("unknown build ({error})"),
    }
}

/// Folders of the explicit source. `None`: the committed file manifest applies.
pub(crate) fn contains_addon_folder(folder: &str) -> Option<bool> {
    static FOLDERS: OnceLock<Option<HashSet<String>>> = OnceLock::new();
    FOLDERS
        .get_or_init(|| {
            let entries = std::fs::read_dir(addons_path()?).ok()?;
            Some(
                entries
                    .flatten()
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect(),
            )
        })
        .as_ref()
        .map(|folders| folders.contains(folder))
}

#[cfg(test)]
mod tests {
    use super::parse_version;

    #[test]
    fn version_file_needs_version_and_build() {
        let expected = Some(("12.2.0".to_owned(), "71601".to_owned()));
        assert_eq!(parse_version("12.2.0.71601\n"), expected);
        assert_eq!(parse_version("12.2.0"), None);
        assert_eq!(parse_version("12.2.0.beta"), None);
    }
}
