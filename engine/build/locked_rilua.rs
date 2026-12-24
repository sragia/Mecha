//! Read the resolved compiler revision from Cargo-generated lock records.

use std::hash::Hasher;
use std::path::Path;

/// Compiler identity of the rilua that is really compiled in: the locked Git revision, or, for the
/// vendored path dependency (which has no lock source), a 40-digit hash of its Rust sources.
/// Cached bytecode is keyed by it, so a VM edit must change it.
#[allow(dead_code)]
pub fn rilua_revision(root: &Path) -> Result<String, String> {
    let lock_path = root.join("Cargo.lock");
    let lock = std::fs::read_to_string(&lock_path)
        .map_err(|error| format!("read {}: {error}", lock_path.display()))?;
    let vendored = root.join("../vendor/rilua/src");
    if !is_path_dependency(&lock) || !vendored.is_dir() {
        return parse_locked_rilua_revision(&lock)
            .map(str::to_owned)
            .map_err(|error| format!("{}: {error}", lock_path.display()));
    }
    println!("cargo:rerun-if-changed={}", vendored.display());
    hash_sources(&vendored).map_err(|error| format!("hash {}: {error}", vendored.display()))
}

fn is_path_dependency(lock: &str) -> bool {
    lock.lines()
        .skip_while(|line| line.trim() != "name = \"rilua\"")
        .take_while(|line| line.trim() != "[[package]]")
        .all(|line| !line.starts_with("source"))
}

fn hash_sources(directory: &Path) -> std::io::Result<String> {
    let mut pending = vec![directory.to_path_buf()];
    let mut files = Vec::new();
    while let Some(path) = pending.pop() {
        for entry in std::fs::read_dir(path)? {
            let path = entry?.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files.sort();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for file in &files {
        hasher.write(file.strip_prefix(directory).unwrap_or(file).to_string_lossy().as_bytes());
        hasher.write(&std::fs::read(file)?);
    }
    Ok(format!("{:040x}", hasher.finish()))
}

pub fn parse_locked_rilua_revision(lock: &str) -> Result<&str, &'static str> {
    let lines: Vec<_> = lock.lines().collect();
    let mut packages = lines
        .split(|line| line.trim() == "[[package]]")
        .filter(|record| quoted_field(record, "name") == Some("rilua"));
    let package = packages.next().ok_or("missing rilua package")?;
    if packages.next().is_some() {
        return Err("multiple rilua packages; compiler identity is ambiguous");
    }
    let source = quoted_field(package, "source").ok_or("rilua is not Git-sourced")?;
    let (repository, revision) = source
        .rsplit_once('#')
        .ok_or("rilua Git source has no resolved revision")?;
    let has_git_repository = repository
        .strip_prefix("git+")
        .is_some_and(|repository| !repository.is_empty());
    let has_full_revision =
        revision.len() == 40 && revision.bytes().all(|byte| byte.is_ascii_hexdigit());
    if !has_git_repository || !has_full_revision {
        return Err("rilua source must identify a Git repository and full 40-digit revision");
    }
    Ok(revision)
}

fn quoted_field<'a>(record: &[&'a str], field: &str) -> Option<&'a str> {
    let (_, value) = record
        .iter()
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| key.trim() == field)?;
    value.trim().strip_prefix('"')?.strip_suffix('"')
}
