use std::fs;
use std::path::{Path, PathBuf};

pub struct SizeEntry {
    pub path: PathBuf,
    pub size: u64,
}

pub fn parse_size(s: &str) -> Result<u64, String> {
    let s = s.trim();
    if s.is_empty() {
        return Err("empty size string".into());
    }

    let (num_part, suffix) = if s.as_bytes().last().unwrap().is_ascii_alphabetic() {
        let split = s.len() - 1;
        (&s[..split], &s[split..])
    } else {
        (s, "")
    };

    let value: f64 = num_part.parse().map_err(|_| format!("invalid number: {num_part}"))?;

    let multiplier: u64 = match suffix.to_ascii_uppercase().as_str() {
        "" | "B" => 1,
        "K" => 1024,
        "M" => 1024 * 1024,
        "G" => 1024 * 1024 * 1024,
        "T" => 1024u64.pow(4),
        "P" => 1024u64.pow(5),
        other => return Err(format!("unknown size suffix: {other}")),
    };

    Ok((value * multiplier as f64) as u64)
}

pub fn format_size(bytes: u64) -> String {
    const UNITS: &[(u64, &str)] = &[
        (1024u64.pow(5), "P"),
        (1024u64.pow(4), "T"),
        (1024u64.pow(3), "G"),
        (1024u64.pow(2), "M"),
        (1024, "K"),
    ];

    for &(threshold, unit) in UNITS {
        if bytes >= threshold {
            return format!("{:.1}{}", bytes as f64 / threshold as f64, unit);
        }
    }
    format!("{bytes}B")
}

fn matches_pattern(name: &str, pattern: &str) -> bool {
    glob::Pattern::new(pattern)
        .map(|p| p.matches(name))
        .unwrap_or(false)
}

pub fn should_exclude(path: &Path, patterns: &[String]) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    for pat in patterns {
        if matches_pattern(name, pat) {
            return true;
        }
        for component in path.components() {
            if let Some(s) = component.as_os_str().to_str() {
                if s == pat {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(unix)]
fn file_disk_size(metadata: &fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    metadata.blocks() * 512
}

#[cfg(not(unix))]
fn file_disk_size(metadata: &fs::Metadata) -> u64 {
    metadata.len()
}

fn walk_files(
    dir: &Path,
    excludes: &[String],
    min_size: u64,
    progress: Option<&dyn Fn(u64)>,
    count: &mut u64,
) -> Vec<SizeEntry> {
    let mut results = Vec::new();

    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return results,
    };

    for entry in entries.flatten() {
        let path = entry.path();

        if should_exclude(&path, excludes) {
            continue;
        }

        let meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(_) => continue,
        };

        if meta.is_dir() {
            results.extend(walk_files(&path, excludes, min_size, progress, count));
        } else if meta.is_file() {
            *count += 1;
            if let Some(cb) = progress {
                cb(*count);
            }
            let size = file_disk_size(&meta);
            if size >= min_size {
                results.push(SizeEntry { path, size });
            }
        }
    }

    results
}

pub fn find_large_files(
    dir: &Path,
    limit: Option<usize>,
    excludes: &[String],
    min_size: u64,
    progress: Option<&dyn Fn(u64)>,
) -> Vec<SizeEntry> {
    let mut count = 0u64;
    let mut results = walk_files(dir, excludes, min_size, progress, &mut count);
    results.sort_unstable_by(|a, b| b.size.cmp(&a.size));
    if let Some(n) = limit {
        results.truncate(n);
    }
    results
}

fn get_dir_size(dir: &Path, excludes: &[String]) -> u64 {
    let mut total = 0u64;

    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return 0,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if should_exclude(&path, excludes) {
            continue;
        }
        let meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.is_dir() {
            total += get_dir_size(&path, excludes);
        } else if meta.is_file() {
            total += file_disk_size(&meta);
        }
    }

    total
}

fn collect_dirs_at_depth(dir: &Path, depth: usize, excludes: &[String]) -> Vec<PathBuf> {
    if depth == 0 {
        return vec![dir.to_path_buf()];
    }

    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return Vec::new(),
    };

    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if should_exclude(&path, excludes) {
            continue;
        }
        if path.is_dir() {
            if depth == 1 {
                dirs.push(path);
            } else {
                dirs.extend(collect_dirs_at_depth(&path, depth - 1, excludes));
            }
        }
    }
    dirs
}

#[cfg(feature = "parallel")]
fn compute_dir_sizes(
    dirs: Vec<PathBuf>,
    excludes: &[String],
    progress: Option<&(dyn Fn(u64) + Sync)>,
) -> Vec<SizeEntry> {
    use rayon::prelude::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    let counter = AtomicU64::new(0);
    dirs.into_par_iter()
        .map(|path| {
            let size = get_dir_size(&path, excludes);
            let count = counter.fetch_add(1, Ordering::Relaxed) + 1;
            if let Some(cb) = progress {
                cb(count);
            }
            SizeEntry { path, size }
        })
        .collect()
}

#[cfg(not(feature = "parallel"))]
fn compute_dir_sizes(
    dirs: Vec<PathBuf>,
    excludes: &[String],
    progress: Option<&dyn Fn(u64)>,
) -> Vec<SizeEntry> {
    let mut count = 0u64;
    dirs.into_iter()
        .map(|path| {
            let size = get_dir_size(&path, excludes);
            count += 1;
            if let Some(cb) = progress {
                cb(count);
            }
            SizeEntry { path, size }
        })
        .collect()
}

pub fn find_large_dirs(
    dir: &Path,
    depth: usize,
    limit: Option<usize>,
    excludes: &[String],
    min_size: u64,
    #[cfg(feature = "parallel")] progress: Option<&(dyn Fn(u64) + Sync)>,
    #[cfg(not(feature = "parallel"))] progress: Option<&dyn Fn(u64)>,
) -> Vec<SizeEntry> {
    let dirs = collect_dirs_at_depth(dir, depth, excludes);
    let mut results: Vec<SizeEntry> = compute_dir_sizes(dirs, excludes, progress)
        .into_iter()
        .filter(|e| e.size >= min_size)
        .collect();
    results.sort_unstable_by(|a, b| b.size.cmp(&a.size));
    if let Some(n) = limit {
        results.truncate(n);
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_size() {
        assert_eq!(parse_size("100").unwrap(), 100);
        assert_eq!(parse_size("1K").unwrap(), 1024);
        assert_eq!(parse_size("1M").unwrap(), 1024 * 1024);
        assert_eq!(parse_size("1G").unwrap(), 1024 * 1024 * 1024);
        assert_eq!(parse_size("1.5G").unwrap(), (1.5 * 1024.0 * 1024.0 * 1024.0) as u64);
    }

    #[test]
    fn test_format_size() {
        assert_eq!(format_size(0), "0B");
        assert_eq!(format_size(512), "512B");
        assert_eq!(format_size(1024), "1.0K");
        assert_eq!(format_size(1024 * 1024), "1.0M");
        assert_eq!(format_size(1024 * 1024 * 1024), "1.0G");
    }

    #[test]
    fn test_should_exclude() {
        let patterns = vec!["node_modules".into(), "*.pyc".into()];
        assert!(should_exclude(Path::new("foo/node_modules"), &patterns));
        assert!(should_exclude(Path::new("test.pyc"), &patterns));
        assert!(!should_exclude(Path::new("src/main.rs"), &patterns));
    }
}
