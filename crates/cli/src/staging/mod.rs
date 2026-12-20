//! Studio and interactive CLI never give an agent the operator's original tree.
//! The authoritative mapping is persisted in the encrypted workspace record.
use crate::{
    Error, Result,
    app::{App, Workspace, safe_path},
};
use melissa_repository::{Repository, RepositorySnapshot};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Origin {
    pub(crate) root: PathBuf,
    pub(crate) snapshot: RepositorySnapshot,
    copy_digest: String,
}

pub(crate) fn contents(snapshot: &RepositorySnapshot) -> BTreeMap<&str, &str> {
    snapshot
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.digest.as_str()))
        .collect()
}

impl Origin {
    pub(crate) fn open(&self, app: &App) -> Result<Repository> {
        let repo = Repository::open(&self.root, Default::default(), vec![])?;
        app.require_separate_workspace(&repo)?;
        if repo.root_identity() != self.snapshot.root_identity {
            return Err(Error::Conflict("Ana projenin klasör kimliği değişti."));
        }
        Ok(repo)
    }
    pub(crate) fn check(&self, app: &App, copy: &RepositorySnapshot) -> Result {
        if copy.digest != self.copy_digest
            || copy.root_identity == self.snapshot.root_identity
            || contents(copy) != contents(&self.snapshot)
        {
            return Err(Error::Conflict("Çalışma kopyası kaynakla eşleşmiyor."));
        }
        self.open(app)?
            .validate_metadata(&self.snapshot, &AtomicBool::new(false))
            .map_err(|_| Error::Conflict("Ana proje değişti. Planı ve izinleri yeniden incele."))
    }
}

pub(crate) struct WorkingCopy {
    dir: tempfile::TempDir,
    pub(crate) origin: Origin,
}
impl WorkingCopy {
    pub(crate) fn capture(app: &App, root: &Path, expected: &str) -> Result<Self> {
        let cancelled = AtomicBool::new(false);
        let repo = Repository::open(root, Default::default(), vec![])?;
        app.require_separate_workspace(&repo)?;
        let original = repo.snapshot_metadata(&cancelled)?;
        if original.digest != expected {
            return Err(Error::Conflict("Proje plan hazırlandıktan sonra değişti."));
        }
        let parent = app.home.parent().ok_or(Error::Io)?;
        safe_path(parent)?;
        let mut builder = tempfile::Builder::new();
        builder.prefix(".melissa-work-").rand_bytes(24);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        let dir = builder.tempdir_in(parent)?;
        let copy = Repository::open(dir.path(), Default::default(), vec![])?;
        app.require_separate_workspace(&copy)?;
        if copy.root_path().starts_with(repo.root_path())
            || repo.root_path().starts_with(copy.root_path())
        {
            return Err(Error::Denied("Ayrı çalışma klasörü gerekli."));
        }
        for entry in &original.files {
            // Source paths have already passed the repository policy. Never
            // follow links, use a hard link or execute a workspace-provided hook.
            repo.source_visibility().check(&entry.path)?;
            let target = dir.path().join(&entry.path);
            let folder = target.parent().ok_or(Error::Repository)?;
            fs::create_dir_all(folder)?;
            safe_path(folder)?;
            let mut f = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(target)?;
            let (version, raw) = repo.read_cancellable(&entry.path, &cancelled)?;
            if version != *entry {
                return Err(Error::Conflict("Dosya kopyalama sırasında değişti."));
            }
            f.write_all(&raw)?;
            f.sync_all()?;
        }
        let initial = copy.snapshot_metadata(&cancelled)?;
        let origin = Origin {
            root: repo.root_path().to_owned(),
            snapshot: original,
            copy_digest: initial.digest.clone(),
        };
        origin.check(app, &initial)?;
        Ok(Self { dir, origin })
    }
    pub(crate) fn path(&self) -> &Path {
        self.dir.path()
    }
    pub(crate) fn persist(self) {
        let _ = self.dir.keep();
    }
}

pub(crate) fn binding(w: &Workspace) -> Result<Option<String>> {
    w.origin
        .as_ref()
        .map(|origin| crate::app::bytes(origin).map(|raw| crate::digest(&raw)))
        .transpose()
}

mod review;

#[cfg(test)]
mod tests;
