//! Measuring installed packages on disk: each file once, what each dependency of a workspace
//! pulls in alone and what several of them share.

use crate::{DirectSize, Error, Result, Section, SizeEntry, SizeReport};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// An installed package: where it is, if it is measured at all, and the packages it depends on.
pub struct Installed {
    pub package: String,
    pub version: Option<String>,
    pub dir: Option<PathBuf>,
    pub deps: Vec<usize>,
}

/// A dependency of the workspace: its package, or none when it is not installed or linked, and
/// whether it is linked (a workspace or a local folder).
pub struct SizeRoot {
    pub name: String,
    pub section: Section,
    pub node: Option<usize>,
    pub linked: bool,
}

/// `start` and everything it depends on, directly or not.
fn closure(nodes: &[Installed], start: usize) -> Vec<usize> {
    let mut seen = HashSet::from([start]);
    let mut todo = vec![start];
    while let Some(i) = todo.pop() {
        for &j in &nodes[i].deps {
            if seen.insert(j) {
                todo.push(j);
            }
        }
    }
    let mut all: Vec<_> = seen.into_iter().collect();
    all.sort_unstable();
    all
}

/// What identifies a file on disk: device and inode where hardlinks exist (pnpm links every
/// file of its store), the path elsewhere.
#[cfg(unix)]
type FileKey = (u64, u64);
#[cfg(not(unix))]
type FileKey = std::path::PathBuf;

#[cfg(unix)]
fn key_and_size(_path: &Path, meta: &std::fs::Metadata) -> (FileKey, u64) {
    use std::os::unix::fs::MetadataExt;
    // Like `du`: the blocks taken, not the length.
    ((meta.dev(), meta.ino()), meta.blocks() * 512)
}

#[cfg(not(unix))]
fn key_and_size(path: &Path, meta: &std::fs::Metadata) -> (FileKey, u64) {
    (path.to_owned(), meta.len())
}

/// Every file and folder of the package in `dir`, without the packages in its own node_modules.
fn measure(dir: &Path) -> Vec<(FileKey, u64)> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_owned()];
    while let Some(dir) = todo.pop() {
        let Ok(meta) = std::fs::symlink_metadata(&dir) else { continue };
        out.push(key_and_size(&dir, &meta));
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                if entry.file_name() != "node_modules" {
                    todo.push(path);
                }
            } else {
                out.push(key_and_size(&path, &meta));
            }
        }
    }
    out
}

/// The sizes of `nodes`, measured in parallel, and of each of `roots` with what it pulls in.
pub fn report(nodes: &[Installed], roots: &[SizeRoot], progress: &(dyn Fn(u32, u32) + Sync)) -> Result<SizeReport> {
    // Measuring is the slow part; spread it over the cores.
    let total = u32::try_from(nodes.len()).unwrap_or(u32::MAX);
    let done = AtomicU32::new(0);
    let next = AtomicU32::new(0);
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).min(16);
    let mut measured: Vec<Vec<(FileKey, u64)>> = Vec::new();
    measured.resize_with(nodes.len(), Vec::new);
    let results = std::sync::Mutex::new(&mut measured);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed) as usize;
                    let Some(node) = nodes.get(i) else { break };
                    let files = node.dir.as_deref().map(measure).unwrap_or_default();
                    results.lock().unwrap_or_else(|e| e.into_inner())[i] = files;
                    let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                    if n.is_multiple_of(25) || n == total {
                        progress(n, total);
                    }
                }
            });
        }
    });

    // Each file counts for the first package that has it.
    let mut seen: HashSet<FileKey> = HashSet::new();
    let mut own = vec![(0u64, 0u32); nodes.len()];
    for (i, files) in measured.into_iter().enumerate() {
        for (key, size) in files {
            if seen.insert(key) {
                own[i].0 += size;
                own[i].1 += 1;
            }
        }
    }
    let entry = |i: usize, name: Option<&str>| {
        let node = &nodes[i];
        let package = node.package.clone();
        SizeEntry {
            name: name.map_or_else(|| package.clone(), str::to_owned),
            package,
            version: node.version.clone(),
            size: own[i].0,
            files: own[i].1,
        }
    };

    let direct_nodes: HashSet<usize> = roots.iter().filter_map(|r| r.node).collect();
    let closures: Vec<Option<Vec<usize>>> = roots.iter().map(|r| r.node.map(|i| closure(nodes, i))).collect();
    // Who pulls in each package that is not a dependency of the workspace itself.
    let mut owners: HashMap<usize, HashSet<usize>> = HashMap::new();
    for (r, closure) in closures.iter().enumerate() {
        for &j in closure.iter().flatten() {
            if !direct_nodes.contains(&j) {
                owners.entry(j).or_default().insert(r);
            }
        }
    }
    let by_size = |a: &SizeEntry, b: &SizeEntry| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name));
    let mut shared: Vec<SizeEntry> = owners.iter().filter(|(_, o)| o.len() > 1).map(|(&j, _)| entry(j, None)).collect();
    shared.sort_by(by_size);

    let packages = roots
        .iter()
        .zip(&closures)
        .enumerate()
        .map(|(r, (root, closure))| {
            let Some(i) = root.node else {
                let entry = SizeEntry { name: root.name.clone(), ..SizeEntry::default() };
                return DirectSize {
                    section: root.section,
                    entry,
                    linked: root.linked,
                    missing: !root.linked,
                    ..DirectSize::default()
                };
            };
            let closure = closure.as_deref().unwrap_or_default();
            let mut exclusive: Vec<SizeEntry> = closure
                .iter()
                .filter(|j| owners.get(j).is_some_and(|o| o.len() == 1 && o.contains(&r)))
                .map(|&j| entry(j, None))
                .collect();
            exclusive.sort_by(by_size);
            DirectSize {
                section: root.section,
                entry: entry(i, Some(&root.name)),
                registry_size: None,
                installed: closure.iter().map(|&j| own[j].0).sum(),
                exclusive,
                linked: false,
                missing: false,
            }
        })
        .collect();

    let total = own.iter().map(|o| o.0).sum();
    let count = u32::try_from(nodes.len()).map_err(|e| Error::internal(e.to_string()))?;
    Ok(SizeReport { packages, shared, total, count })
}
