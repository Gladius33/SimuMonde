//! Operator copies for the explicit bounded parallel Pulse timing route.
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

const MAX_ENTRIES: usize = 4096;
const MAX_DEPTH: usize = 12;
const MAX_FILE: u64 = 8 * 1024 * 1024;
const MAX_SET: u64 = 64 * 1024 * 1024;

fn invalid() -> io::Error {
    io::Error::other("independent technical data copies did not verify")
}

type Roster = BTreeMap<PathBuf, Option<u64>>;

fn collect(root: &Path) -> io::Result<Roster> {
    let mut roster = BTreeMap::new();
    let mut pending = vec![(PathBuf::new(), 0)];
    let mut size = 0u64;
    while let Some((parent, depth)) = pending.pop() {
        for entry in fs::read_dir(root.join(&parent))? {
            let entry = entry?;
            let relative = parent.join(entry.file_name());
            let kind = entry.file_type()?;
            if roster.len() == MAX_ENTRIES {
                return Err(invalid());
            }
            if kind.is_dir() {
                if depth == MAX_DEPTH {
                    return Err(invalid());
                }
                pending.push((relative.clone(), depth + 1));
                roster.insert(relative, None);
            } else if kind.is_file() {
                let info = fs::symlink_metadata(entry.path())?;
                if !info.is_file() || info.len() > MAX_FILE {
                    return Err(invalid());
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt as _;
                    if info.nlink() != 1 {
                        return Err(invalid());
                    }
                }
                size += info.len();
                if size > MAX_SET {
                    return Err(invalid());
                }
                roster.insert(relative, Some(info.len()));
            } else {
                return Err(invalid());
            }
        }
    }
    Ok(roster)
}

fn file(root: &Path, relative: &Path, size: u64) -> io::Result<Vec<u8>> {
    let path = root.join(relative);
    let entry = fs::symlink_metadata(&path)?;
    if !entry.is_file() || entry.len() != size {
        return Err(invalid());
    }
    let handle = fs::File::open(&path)?;
    let opened = handle.metadata()?;
    if !opened.is_file() || opened.len() != size {
        return Err(invalid());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        if entry.dev() != opened.dev() || entry.ino() != opened.ino() || opened.nlink() != 1 {
            return Err(invalid());
        }
    }
    let mut raw = Vec::new();
    handle.take(size + 1).read_to_end(&mut raw)?;
    if raw.len() as u64 != size {
        return Err(invalid());
    }
    Ok(raw)
}

pub(crate) fn exact_copies(roots: [&Path; 3]) -> io::Result<[PathBuf; 3]> {
    let [a, b, c] = roots;
    let roots = [a.canonicalize()?, b.canonicalize()?, c.canonicalize()?];
    if (1..roots.len())
        .any(|i| (0..i).any(|j| roots[i].starts_with(&roots[j]) || roots[j].starts_with(&roots[i])))
    {
        return Err(invalid());
    }
    let first = collect(&roots[0])?;
    if first.is_empty() || collect(&roots[1])? != first || collect(&roots[2])? != first {
        return Err(invalid());
    }
    for (name, size) in first {
        let Some(size) = size else { continue };
        let observed = file(&roots[0], &name, size)?;
        for root in &roots[1..] {
            if file(root, &name, size)? != observed {
                return Err(invalid());
            }
        }
    }
    Ok(roots)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    #[test]
    fn timing_parallel_inputs_require_three_complete_disjoint_byte_exact_copies() {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let work = std::env::temp_dir().join(format!(
            "simumonde-timing-parallel-input-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        fs::create_dir(&work).unwrap();
        let _cleanup = Cleanup(work.clone());
        let roots = ["a", "b", "c"].map(|v| work.join(v));
        for root in &roots {
            fs::create_dir_all(root.join("patients")).unwrap();
            fs::write(root.join("technical-data-manifest.json"), b"same manifest").unwrap();
            fs::write(root.join("patients/case.json"), b"same bytes").unwrap();
        }
        let paths = roots.each_ref().map(PathBuf::as_path);
        assert!(exact_copies(paths).is_ok());
        assert!(exact_copies([paths[0], paths[1], paths[0]]).is_err());
        assert!(exact_copies([paths[0], paths[1], &roots[0].join("patients")]).is_err());
        fs::write(roots[1].join("patients/case.json"), b"more bytes").unwrap();
        assert!(exact_copies(paths).is_err()); // same size and manifest, different data
        let changed = roots[1].join("patients/case.json");
        fs::remove_file(&changed).unwrap();
        assert!(exact_copies(paths).is_err());
        #[cfg(unix)]
        {
            fs::hard_link(roots[0].join("patients/case.json"), &changed).unwrap();
            assert!(exact_copies(paths).is_err());
            fs::remove_file(&changed).unwrap();
            std::os::unix::fs::symlink(roots[0].join("patients/case.json"), &changed).unwrap();
            assert!(exact_copies(paths).is_err());
        }
    }
}
