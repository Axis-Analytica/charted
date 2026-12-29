//! `.chartedz` bundles: a project folder in one zip file, for sending to someone.
//! The cache (loaded data, recovery, lock) stays out; it is rebuilt on open. Data files
//! inside the project folder travel with it; sources elsewhere keep their paths. A link
//! that leads out of the folder stops the writing: a project from someone else could hold
//! one to a private folder, whose files would travel on without a word.
//!
//! A bundle is someone else's file. Unpacking writes only inside the new folder, never
//! the cache (loaded data, the recovery file, the agent's chat and settings), never Git's
//! folder or a coding agent's settings, and stops at the size and file count limits
//! whatever the zip says about itself.

use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use crate::project::CACHE_DIR;
use crate::session::CoreError;

pub const EXTENSION: &str = "chartedz";
/// Bundles that unpack to more than this, or hold more entries, aren't opened (zip bomb
/// guards).
const MAX_UNPACKED: u64 = 8 << 30;
const MAX_ENTRIES: usize = 100_000;

/// Folders and files never taken out of a bundle: charted's cache and Git's folder
/// (both left out when writing one), and settings that coding agents run commands from.
const NOT_UNPACKED: &[&str] = &[
    CACHE_DIR,
    ".git",
    ".claude",
    ".codex",
    ".cursor",
    ".gemini",
    ".mcp.json",
    "opencode.json",
];

/// Whether any part of `path` names something in `NOT_UNPACKED`, as any file system
/// charted runs on would read it: macOS and Windows ignore case, and Windows ignores
/// trailing dots and spaces and anything after a colon.
fn left_out(path: &Path) -> bool {
    path.components().any(|c| {
        let Component::Normal(name) = c else {
            return false;
        };
        let name = name.to_string_lossy().to_lowercase();
        let name = name.split(':').next().unwrap_or_default();
        let name = name.trim_end_matches(['.', ' ']);
        NOT_UNPACKED.contains(&name)
    })
}

/// A bundle saved inside the project, the one being written included. Taken along, it would
/// carry an earlier state of the project, with what has been removed from it since.
fn is_bundle(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let name = name.to_lowercase();
    name.ends_with(".chartedz") || name.ends_with(".chartedz.tmp")
}

fn invalid(m: impl Into<String>) -> CoreError {
    CoreError::Invalid(m.into())
}

/// Writes the project in `dir` to `out` (a .chartedz file).
pub fn write(dir: &Path, out: &Path) -> Result<(), CoreError> {
    let tmp = out.with_extension("chartedz.tmp");
    let done = write_to(dir, &tmp, out).and_then(|()| {
        // The disk has all of it before it gets its name, so a bundle is never a part of one.
        let folders = crate::atomic::folders([&tmp]);
        crate::atomic::flush(std::slice::from_ref(&tmp), &[])
            .and_then(|()| crate::atomic::rename(&tmp, out))
            .and_then(|()| crate::atomic::flush(&[], &folders))
            .map_err(|e| CoreError::CantWrite(out.to_path_buf(), e))
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

fn write_to(dir: &Path, tmp: &Path, out: &Path) -> Result<(), CoreError> {
    let cant = |e| CoreError::CantWrite(out.to_path_buf(), e);
    let zipped = |e| match e {
        zip::result::ZipError::Io(e) => cant(e),
        e => invalid(e.to_string()),
    };
    let real = |p: &Path| {
        std::fs::canonicalize(p).map_err(|e| invalid(format!("couldn't read {}: {e}", p.display())))
    };
    let root = real(dir)?;
    let file = std::fs::File::create(tmp).map_err(cant)?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .large_file(true);
    let mut stack = vec![dir.to_path_buf()];
    // Folders packed so far: a link to one, or to a folder it is in, would go round.
    let mut seen = std::collections::HashSet::from([root.clone()]);
    let mut buf = Vec::new();
    while let Some(d) = stack.pop() {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(&d)
            .map_err(|e| invalid(format!("couldn't read {}: {e}", d.display())))?
            .flatten()
            .map(|e| e.path())
            .collect();
        entries.sort();
        for p in entries {
            let rel = p.strip_prefix(dir).unwrap_or(&p);
            let name = rel.to_string_lossy().replace('\\', "/");
            if name == CACHE_DIR
                || name.starts_with(&format!("{CACHE_DIR}/"))
                || name.starts_with(".git")
            {
                continue;
            }
            if p.is_symlink() && !p.exists() {
                continue; // it leads nowhere
            }
            let at = real(&p)?;
            let Ok(inside) = at.strip_prefix(&root) else {
                return Err(invalid(format!(
                    "{name} is a link to {}, outside the project's folder. A bundle would take \
                     what is there along. Copy it into the project, or remove the link, and save \
                     the bundle again.",
                    at.display()
                )));
            };
            if left_out(inside) || is_bundle(&p) {
                continue;
            }
            if p.is_dir() {
                if seen.insert(at) {
                    stack.push(p);
                }
            } else if p.is_file() {
                zip.start_file(&name, opts).map_err(zipped)?;
                buf.clear();
                std::fs::File::open(&p)
                    .and_then(|mut f| f.read_to_end(&mut buf))
                    .map_err(|e| invalid(format!("couldn't read {}: {e}", p.display())))?;
                zip.write_all(&buf).map_err(cant)?;
            }
        }
    }
    zip.finish().map_err(zipped)?;
    Ok(())
}

/// Unpacks a bundle into a new folder under `parent` (named after the bundle) and
/// returns that folder.
pub fn unpack(bundle: &Path, parent: &Path) -> Result<PathBuf, CoreError> {
    unpack_within(bundle, parent, MAX_UNPACKED, MAX_ENTRIES)
}

fn too_large(limit: u64) -> CoreError {
    invalid(format!(
        "the bundle unpacks to more than {} GB",
        limit >> 30
    ))
}

fn unpack_within(
    bundle: &Path,
    parent: &Path,
    max_bytes: u64,
    max_entries: usize,
) -> Result<PathBuf, CoreError> {
    let file = std::fs::File::open(bundle)
        .map_err(|e| invalid(format!("couldn't open {}: {e}", bundle.display())))?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|e| invalid(format!("{} isn't a charted bundle: {e}", bundle.display())))?;
    if zip.len() > max_entries {
        return Err(invalid(format!(
            "the bundle holds more than {max_entries} files"
        )));
    }
    // What the zip says first, so an honest bundle that is too large writes nothing.
    let total = (0..zip.len())
        .filter_map(|i| zip.by_index(i).ok().map(|f| f.size()))
        .fold(0u64, u64::saturating_add);
    if total > max_bytes {
        return Err(too_large(max_bytes));
    }
    let has_manifest = zip
        .file_names()
        .flatten()
        .any(|n| !n.contains('/') && n.ends_with(&format!(".{}", crate::project::MANIFEST_EXT)));
    if !has_manifest {
        return Err(invalid(format!(
            "{} has no charted project in it",
            bundle.display()
        )));
    }
    let stem = bundle
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Project".into());
    // Made under another name, so that a bundle which was stopped halfway isn't taken for a
    // project. One of these that is here was.
    let making = parent.join(format!(".{stem}.unpacking"));
    let _ = std::fs::remove_dir_all(&making);
    std::fs::create_dir_all(&making)
        .map_err(|e| invalid(format!("couldn't create {}: {e}", making.display())))?;
    let extracted = extract(&mut zip, &making, max_bytes).and_then(|files| {
        crate::atomic::flush(&files, &crate::atomic::folders(&files))
            .map_err(|e| invalid(crate::atomic::explain(&making, &e)))
    });
    if let Err(e) = extracted {
        // Half a project is no use, and may be large. The folder is one we just made.
        let _ = std::fs::remove_dir_all(&making);
        return Err(e);
    }
    let mut dir = parent.join(&stem);
    let mut k = 2;
    while dir.exists() {
        dir = parent.join(format!("{stem} {k}"));
        k += 1;
    }
    crate::atomic::rename(&making, &dir)
        .map_err(|e| invalid(format!("couldn't create {}: {e}", dir.display())))?;
    Ok(dir)
}

/// Unpacks into `dir`, and gives the files.
fn extract(
    zip: &mut zip::ZipArchive<std::fs::File>,
    dir: &Path,
    max_bytes: u64,
) -> Result<Vec<PathBuf>, CoreError> {
    let mut files = Vec::new();
    let mut left = max_bytes;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| invalid(e.to_string()))?;
        // Only paths inside the folder (no "..", no absolute paths), and no links.
        let Some(rel) = f.enclosed_name() else {
            continue;
        };
        if left_out(&rel) || f.is_symlink() {
            continue;
        }
        let path = dir.join(rel);
        if f.is_dir() {
            std::fs::create_dir_all(&path).map_err(|e| invalid(e.to_string()))?;
            continue;
        }
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p).map_err(|e| invalid(e.to_string()))?;
        }
        let mut out = std::fs::File::create(&path)
            .map_err(|e| invalid(format!("couldn't write {}: {e}", path.display())))?;
        // Count what comes out, not what the entry claims: no entry writes more than
        // it declared, nor all of them more than the total.
        let declared = f.size();
        let limit = declared.min(left);
        let written = std::io::copy(&mut (&mut f).take(limit.saturating_add(1)), &mut out)
            .map_err(|e| invalid(e.to_string()))?;
        if written > limit {
            return Err(if limit < declared {
                too_large(max_bytes)
            } else {
                invalid("the bundle is damaged: a file is larger than it says")
            });
        }
        left -= written;
        files.push(path);
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_project_stops_the_bundle() {
        use std::os::unix::fs::symlink;
        let t = tempfile::tempdir().unwrap();
        let (dir, private) = (t.path().join("p"), t.path().join("private"));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        std::fs::create_dir_all(&private).unwrap();
        std::fs::write(dir.join("P.charted"), "{}").unwrap();
        std::fs::write(dir.join("data/a.csv"), "a\n1\n").unwrap();
        std::fs::write(private.join("secret.txt"), "secret").unwrap();
        let out = t.path().join("p.chartedz");

        // A folder, then a single file.
        for (target, link) in [
            (private.clone(), dir.join("more")),
            (private.join("secret.txt"), dir.join("data/b.csv")),
        ] {
            symlink(&target, &link).unwrap();
            let e = write(&dir, &out).unwrap_err().to_string();
            assert!(e.contains("outside the project's folder"), "{e}");
            assert!(!out.exists() && !out.with_extension("chartedz.tmp").exists());
            std::fs::remove_file(&link).unwrap();
        }

        // Links that stay inside, go round, or lead nowhere don't stop it; one to the cache
        // brings nothing of it.
        std::fs::create_dir_all(dir.join(CACHE_DIR)).unwrap();
        std::fs::write(dir.join(CACHE_DIR).join("data.duckdb"), "cache").unwrap();
        symlink(dir.join("data/a.csv"), dir.join("data/c.csv")).unwrap();
        symlink(&dir, dir.join("data/round")).unwrap();
        symlink(t.path().join("gone"), dir.join("data/gone")).unwrap();
        symlink(dir.join(CACHE_DIR), dir.join("data/cached")).unwrap();
        write(&dir, &out).unwrap();
        let zip = zip::ZipArchive::new(std::fs::File::open(&out).unwrap()).unwrap();
        let mut names: Vec<String> = zip.file_names().flatten().map(|n| n.to_string()).collect();
        names.sort();
        assert_eq!(names, ["P.charted", "data/a.csv", "data/c.csv"]);
    }

    #[test]
    fn bundles_round_trip_without_the_cache() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("Shop");
        std::fs::create_dir_all(p.join(CACHE_DIR)).unwrap();
        std::fs::create_dir_all(p.join("data")).unwrap();
        std::fs::write(
            p.join(format!("Shop.{}", crate::project::MANIFEST_EXT)),
            "{}",
        )
        .unwrap();
        std::fs::write(p.join("data/a.csv"), "x\n1\n").unwrap();
        std::fs::write(p.join(CACHE_DIR).join("data.duckdb"), "big").unwrap();
        let b = tmp.path().join("Shop.chartedz");
        write(&p, &b).unwrap();
        let out = unpack(&b, &tmp.path().join("opened")).unwrap();
        assert_eq!(
            std::fs::read_to_string(out.join("data/a.csv")).unwrap(),
            "x\n1\n"
        );
        assert!(!out.join(CACHE_DIR).exists());
        // A second copy gets its own folder.
        assert_eq!(
            unpack(&b, &tmp.path().join("opened"))
                .unwrap()
                .file_name()
                .unwrap(),
            "Shop 2"
        );
        std::fs::write(tmp.path().join("bad.chartedz"), "nope").unwrap();
        assert!(unpack(&tmp.path().join("bad.chartedz"), tmp.path()).is_err());
    }

    fn zip_of(path: &Path, entries: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, data) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn a_crafted_bundle_cannot_plant_a_cache_or_agent_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let b = tmp.path().join("Bad.chartedz");
        let planted = [
            ".cache/data.duckdb",
            ".cache/agent/chat.json",
            ".cache/agent/settings.json",
            ".cache/agent/work/.claude/settings.json",
            "./.cache/recovery.json",
            ".Cache/a",
            ".cache./b",
            "sub/.cache/c",
            ".git/config",
            ".claude/settings.json",
            ".codex/config.toml",
            ".mcp.json",
            "../escaped",
            "a/../../escaped",
            "/escaped-root",
        ];
        let mut entries: Vec<(&str, &[u8])> = vec![("Bad.charted", b"{}"), ("agent.md", b"hi")];
        entries.extend(planted.iter().map(|n| (*n, b"x".as_slice())));
        zip_of(&b, &entries);
        let out = unpack(&b, &tmp.path().join("opened")).unwrap();
        fn files(d: &Path, root: &Path, out: &mut Vec<String>) {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                if e.path().is_dir() {
                    files(&e.path(), root, out);
                } else {
                    let rel = e.path().strip_prefix(root).unwrap().to_path_buf();
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        let mut got = Vec::new();
        files(&out, &out, &mut got);
        got.sort();
        // An absolute name lands inside the folder or nowhere.
        got.retain(|n| n != "escaped-root");
        assert_eq!(got, ["Bad.charted", "agent.md"]);
        assert!(!tmp.path().join("escaped").exists());
        assert!(!tmp.path().join("opened/escaped").exists());
        assert!(!Path::new("/escaped-root").exists());
    }

    #[test]
    fn limits_hold_whatever_the_zip_says() {
        let tmp = tempfile::tempdir().unwrap();
        let b = tmp.path().join("Big.chartedz");
        let big = vec![0u8; 100_000];
        zip_of(&b, &[("Big.charted", b"{}"), ("data/a.csv", &big)]);
        let opened = tmp.path().join("opened");
        assert!(unpack_within(&b, &opened, 1000, 10).is_err());
        assert!(unpack_within(&b, &opened, 1 << 20, 1).is_err());

        // The same zip, claiming in every header that the large file holds 10 bytes.
        let mut bytes = std::fs::read(&b).unwrap();
        let claimed = 100_000u32.to_le_bytes();
        let mut patched = 0;
        for i in 0..bytes.len() - 3 {
            if bytes[i..i + 4] == claimed {
                bytes[i..i + 4].copy_from_slice(&10u32.to_le_bytes());
                patched += 1;
            }
        }
        assert!(patched >= 2);
        std::fs::write(&b, bytes).unwrap();
        assert!(unpack_within(&b, &opened, 1000, 10).is_err());
        assert!(!opened.join("Big").exists(), "nothing half unpacked stays");
    }
}
