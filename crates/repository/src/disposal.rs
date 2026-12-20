//! Disposal of a previously reviewed Studio copy, one pinned entry at a time.
//! Never recursively delete arbitrary paths or follow an unreviewed entry.
use crate::{Error, Repository, RepositorySnapshot, Result, paths};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

fn inventory(
    repo: &Repository,
    snapshot: &RepositorySnapshot,
) -> Result<BTreeMap<PathBuf, String>> {
    let root = repo.root_path();
    if !root
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|name| name.strip_prefix(".melissa-work-"))
        .is_some_and(|part| {
            part.len() == 24
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        })
    {
        return Err(Error::Denied("expected disposable Studio copy"));
    }
    repo.validate_metadata(snapshot, &AtomicBool::new(false))?;
    let mut entries = BTreeSet::new();
    let mut folders = BTreeSet::from([root.to_path_buf()]);
    for v in &snapshot.files {
        paths::relative(&v.path)?;
        let name = root.join(&*paths::native(&v.path));
        for folder in name.ancestors().skip(1).take_while(|f| *f != root) {
            folders.insert(folder.to_path_buf());
        }
        entries.insert(name);
    }
    let mut identities = BTreeMap::new();
    for folder in &folders {
        let held = paths::pin(folder, true, false)?;
        if folder == root && held.identity != snapshot.root_identity {
            return Err(Error::Stale("copy root changed"));
        }
        for item in fs::read_dir(folder)? {
            let item = item?;
            let ty = item.file_type()?;
            if !(ty.is_file() && entries.contains(&item.path())
                || ty.is_dir() && folders.contains(&item.path()))
            {
                return Err(Error::Denied(
                    "unexpected file, link or empty directory in working copy",
                ));
            }
        }
        identities.insert(folder.clone(), held.identity);
    }
    Ok(identities)
}

impl Repository {
    pub fn disposable_inventory(&self, snapshot: &RepositorySnapshot) -> Result<String> {
        Ok(crate::digest(&serde_json::to_vec(&inventory(
            self, snapshot,
        )?)?))
    }
    /// The caller persists intent before this call. Unknown outcomes require
    /// reconciliation. Content and root identity must match the review.
    pub fn dispose_copy(self, snapshot: &RepositorySnapshot, expected: &str) -> Result<()> {
        let folders = inventory(&self, snapshot)?;
        if crate::digest(&serde_json::to_vec(&folders)?) != expected {
            return Err(Error::Stale("directory inventory changed"));
        }
        let root = self.root_path().to_owned();
        for v in &snapshot.files {
            let mut file = paths::pin_delete(&root.join(&*paths::native(&v.path)))?;
            if file.identity != v.identity || self.read_locked(&mut file, &v.path)?.0 != *v {
                return Err(Error::Stale("copy file changed during disposal"));
            }
            paths::delete(file)?;
        }
        drop(self);
        for (folder, identity) in folders.into_iter().rev() {
            let dir = paths::pin_delete_directory(&folder)?;
            if dir.identity != identity || fs::read_dir(&folder)?.next().is_some() {
                return Err(Error::Stale("disposable directory changed"));
            }
            paths::delete(dir)?;
        }
        if !matches!(fs::symlink_metadata(Path::new(&root)),Err(ref e) if e.kind()==std::io::ErrorKind::NotFound)
        {
            return Err(Error::Stale("copy path reappeared"));
        }
        Ok(())
    }
}
