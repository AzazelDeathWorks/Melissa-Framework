//! Explicitly imported project documents. Only a separate, one-shot fetch
//! command has network access. An archive never acquires a tool permission.
mod answer;
mod index;
#[cfg(test)]
mod tests;
mod web;

use crate::{
    Error, Result,
    app::{App, absolute, bytes, decode, nonce, now, safe_path},
    console::settings::atomic,
    digest,
    project_memory::namespace,
    settings::validate_local_id,
};
pub(crate) use index::Cache;
use melissa_repository::Repository;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use zeroize::Zeroizing;

const MAX_TEXT: usize = 512 * 1024;
const MAX_VOLUME: usize = 32 * 1024 * 1024;
const MAX_SOURCES: usize = 256;
const MAX_MANIFEST: usize = 512 * 1024;
const STALE: Error = Error::Conflict("Arşiv veya proje değişti. Kaynakları yenile.");
const LIMIT: Error =
    Error::Usage("Arşiv sınırı aşıldı. En fazla 256 belge ve toplam 32 MiB metin ekleyebilirsin.");

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Source {
    id: String,
    title: String,
    version: String,
    url: Option<String>,
    observed_ms: u64,
    digest: String,
    size: usize,
    passages: usize,
    format: String,
    #[serde(default)]
    etag: Option<String>,
    #[serde(default)]
    last_modified: Option<String>,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Catalog {
    revision: u64,
    sources: Vec<Source>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Request {
    List {},
    Use {
        project: String,
        revision: u64,
        operation: Operation,
    },
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Operation {
    Import {
        title: String,
        version: String,
        url: Option<String>,
        text: String,
        html: bool,
        replace: Option<String>,
    },
    Fetch {
        title: String,
        version: String,
        url: String,
        replace: Option<String>,
        allow_once: bool,
    },
    Remove {
        id: String,
    },
    Search {
        query: String,
    },
    Hybrid {
        query: String,
        embedding: index::hybrid::Options,
    },
    Answer {
        request: answer::Question,
    },
    Open {
        id: String,
        digest: String,
        offset: usize,
    },
}
pub(crate) fn parse(raw: &[u8]) -> Result<Request> {
    if raw.len() > 2 * 1024 * 1024 {
        return Err(LIMIT);
    }
    decode(raw).map_err(|_| Error::Usage("Arşiv isteği geçersiz."))
}

fn title_check(title: &str, version: &str) -> Result {
    if title.trim().is_empty()
        || title.len() > 180
        || version.len() > 64
        || title.chars().chain(version.chars()).any(char::is_control)
    {
        return Err(Error::Usage(
            "Belge adı 1–180 bayt ve sürüm en fazla 64 bayt olmalı.",
        ));
    }
    Ok(())
}
fn text_check(text: &str) -> Result {
    if text.trim().is_empty()
        || text.len() > MAX_TEXT
        || text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\t' | '\r' | '\n'))
    {
        return Err(Error::Usage(
            "Belge boş, ikili veya 512 KiB sınırının üzerinde.",
        ));
    }
    Ok(())
}
fn read_limited(path: &Path, limit: usize) -> Result<Vec<u8>> {
    safe_path(path)?;
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(Error::Store);
    }
    let file = fs::File::open(path)?;
    if file.metadata()?.len() > limit as u64 + 1024 {
        return Err(Error::Store);
    }
    let mut raw = Vec::new();
    file.take(limit as u64 + 1024).read_to_end(&mut raw)?;
    Ok(raw)
}
struct Archive<'a> {
    app: &'a App,
    project: String,
    directory: PathBuf,
    _lock: fs::File,
}
impl<'a> Archive<'a> {
    fn new(app: &'a App, root: &Path) -> Result<Self> {
        let repo = Repository::open(&absolute(root)?, Default::default(), vec![])?;
        app.require_separate_workspace(&repo)?;
        let project = namespace(&repo).project;
        let directory = app
            .home
            .join("projects")
            .join(project.strip_prefix("blake3:").ok_or(Error::Store)?)
            .join("library");
        let path = directory.join("archive.lock");
        safe_path(&path)?;
        fs::create_dir_all(&directory)?;
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)?;
        lock.try_lock()
            .map_err(|_| Error::Conflict("Arşiv şu anda kullanımda. Yeniden dene."))?;
        Ok(Self {
            app,
            project,
            directory,
            _lock: lock,
        })
    }
    fn aad(&self, part: &str) -> String {
        format!("melissa.private-library/v1:{}:{part}", self.project)
    }
    fn body_path(&self, id: &str) -> Result<PathBuf> {
        validate_local_id(id)?;
        let path = self.directory.join(format!("source-{id}.enc"));
        safe_path(&path)?;
        Ok(path)
    }
    fn load(&self) -> Result<Catalog> {
        let path = self.directory.join("catalog.enc");
        safe_path(&path)?;
        if !path.try_exists()? {
            for entry in fs::read_dir(&self.directory)? {
                if entry?.file_name().to_string_lossy().starts_with("source-") {
                    return Err(Error::Store);
                }
            }
            return Ok(Catalog::default());
        }
        let raw = read_limited(&path, MAX_MANIFEST)?;
        let plain = Zeroizing::new(self.app.key.open(&raw, self.aad("catalog").as_bytes())?);
        let cat: Catalog = decode(&plain)?;
        if cat.sources.len() > MAX_SOURCES
            || cat.sources.iter().any(|s| s.size > MAX_TEXT)
            || cat.volume() > MAX_VOLUME
        {
            return Err(Error::Store);
        }
        Ok(cat)
    }
    fn read(&self, src: &Source) -> Result<Zeroizing<String>> {
        let raw = read_limited(&self.body_path(&src.id)?, MAX_TEXT)?;
        let plain = self.app.key.open(&raw, self.aad(&src.id).as_bytes())?;
        let text = Zeroizing::new(String::from_utf8(plain).map_err(|_| Error::Store)?);
        if text.len() != src.size || digest(text.as_bytes()) != src.digest {
            return Err(Error::Store);
        }
        Ok(text)
    }
    fn sync(&self) -> Result {
        #[cfg(unix)]
        fs::File::open(&self.directory)?.sync_all()?;
        Ok(())
    }
    fn save(&self, cat: &mut Catalog) -> Result {
        cat.revision = cat.revision.checked_add(1).ok_or(Error::Store)?;
        let data = Zeroizing::new(bytes(cat)?);
        if data.len() > MAX_MANIFEST {
            return Err(LIMIT);
        }
        atomic(
            self.app,
            &self.directory.join("catalog.enc"),
            &data,
            self.aad("catalog").as_bytes(),
        )?;
        self.sync()
    }
    fn view(&self, cat: &Catalog) -> Value {
        json!({"project":self.project,"revision":cat.revision,"sources":cat.sources,"bytes":cat.volume(),"max_bytes":MAX_VOLUME,
            "max_sources":MAX_SOURCES,"network_default":false,"answer_model":answer::available(self.app)})
    }
    // Delete only authenticated, superseded bodies. A crash can leave an
    // unreferenced body but never a catalog referring to a partial file.
    fn sweep(&self, cat: &Catalog) -> Result {
        for entry in fs::read_dir(&self.directory)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(id) = name
                .to_str()
                .and_then(|n| n.strip_prefix("source-"))
                .and_then(|n| n.strip_suffix(".enc"))
            else {
                continue;
            };
            if validate_local_id(id).is_err() || cat.sources.iter().any(|s| s.id == id) {
                continue;
            }
            let path = self.body_path(id)?;
            let raw = read_limited(&path, MAX_TEXT)?;
            let _verified = Zeroizing::new(self.app.key.open(&raw, self.aad(id).as_bytes())?);
            fs::remove_file(path)?;
            self.sync()?;
        }
        Ok(())
    }
    fn commit(
        &self,
        cat: &mut Catalog,
        cache: &mut Cache,
        replace: Option<&str>,
        new: Option<(Source, String)>,
    ) -> Result<Value> {
        self.sweep(cat)?;
        if let Some(id) = replace {
            let pos = cat.sources.iter().position(|s| s.id == id).ok_or(STALE)?;
            cat.sources.remove(pos);
        }
        if let Some((src, text)) = new {
            if cat.sources.iter().map(|s| s.passages).sum::<usize>() + src.passages
                > index::MAX_PASSAGES
            {
                return Err(Error::Usage("120.000 metin parçası sınırı aşıldı."));
            }
            if cat.sources.len() >= MAX_SOURCES || cat.volume() + src.size > MAX_VOLUME {
                return Err(LIMIT);
            }
            if cat
                .sources
                .iter()
                .any(|s| s.digest == src.digest && src.version == s.version)
            {
                return Err(Error::Conflict("Aynı içerik ve sürüm arşivde zaten var."));
            }
            if cat.revision == 0 {
                self.save(cat)?;
            }
            let path = self.body_path(&src.id)?;
            if path.try_exists()? {
                return Err(Error::Store);
            }
            atomic(
                self.app,
                &path,
                text.as_bytes(),
                self.aad(&src.id).as_bytes(),
            )?;
            self.sync()?;
            cat.sources.push(src);
        }
        cache.clear();
        self.save(cat)?;
        let mut result = self.view(cat);
        result["cleanup_pending"] = json!(self.sweep(cat).is_err());
        Ok(result)
    }
}
impl Catalog {
    fn volume(&self) -> usize {
        self.sources.iter().map(|s| s.size).sum()
    }
    fn source(&self, id: &str) -> Result<&Source> {
        self.sources.iter().find(|s| s.id == id).ok_or(STALE)
    }
}
fn prepare(
    title: String,
    version: String,
    url: Option<String>,
    text: String,
    format: &str,
) -> Result<(Source, String)> {
    title_check(&title, &version)?;
    text_check(&text)?;
    let url = url
        .map(|s| web::address(&s, false).map(|u| u.to_string()))
        .transpose()?;
    let src = Source {
        id: nonce()?,
        title: title.trim().into(),
        version: version.trim().into(),
        url,
        observed_ms: now()?,
        size: text.len(),
        passages: index::count(&text)?,
        digest: digest(text.as_bytes()),
        format: format.into(),
        etag: None,
        last_modified: None,
    };
    Ok((src, text))
}

fn local(app: &App, root: &Path, cache: &mut Cache, req: Request) -> Result<Value> {
    let archive = Archive::new(app, root)?;
    let mut cat = archive.load()?;
    let Request::Use {
        project,
        revision,
        operation,
    } = req
    else {
        return Ok(archive.view(&cat));
    };
    if project != archive.project || revision != cat.revision {
        return Err(STALE);
    }
    match operation {
        Operation::Import {
            title,
            version,
            url,
            text,
            html,
            replace,
        } => {
            let text = if html { web::extract(&text)? } else { text };
            let new = prepare(
                title,
                version,
                url,
                text,
                if html { "html" } else { "text" },
            )?;
            archive.commit(&mut cat, cache, replace.as_deref(), Some(new))
        }
        Operation::Remove { id } => archive.commit(&mut cat, cache, Some(&id), None),
        Operation::Search { query } => cache.search(&archive, &cat, &query),
        Operation::Open { id, digest, offset } => {
            let src = cat.source(&id)?;
            if src.digest != digest {
                return Err(STALE);
            }
            let text = archive.read(src)?;
            index::excerpt(src, &text, offset)
        }
        Operation::Hybrid { .. } | Operation::Answer { .. } => {
            Err(Error::Denied("Model onayı gerekli."))
        }
        Operation::Fetch { .. } => {
            Err(Error::Denied("Ağ işlemi için tek kullanım izni gerekiyor."))
        }
    }
}

// A one-shot network grant is consumed before sending. Never retry a failed
// request. Changes during the fetch invalidate the result instead of silently
// replacing a newer document.
pub(crate) async fn handle(
    home: PathBuf,
    root: PathBuf,
    cache: Arc<Mutex<Cache>>,
    req: Request,
) -> Result<Value> {
    if let Request::Use {
        project,
        revision,
        operation: Operation::Answer { request },
    } = req
    {
        return answer::run(home, root, project, revision, request).await;
    }
    if let Request::Use {
        project,
        revision,
        operation: Operation::Hybrid { query, embedding },
    } = req
    {
        return index::hybrid::search(home, root, cache, project, revision, query, embedding).await;
    }
    let Request::Use {
        project,
        revision,
        operation:
            Operation::Fetch {
                title,
                version,
                url,
                replace,
                allow_once,
            },
    } = req
    else {
        return tokio::task::spawn_blocking(move || {
            let app = App::open(&home)?;
            let mut guard = cache
                .try_lock()
                .map_err(|_| Error::Conflict("Arşiv işlemi sürüyor."))?;
            let search = matches!(
                &req,
                Request::Use {
                    operation: Operation::Search { .. },
                    ..
                }
            );
            let result = local(&app, &root, &mut guard, req);
            if search {
                if result.is_ok() {
                    guard.arm(&cache, std::time::Duration::from_secs(120));
                } else if matches!(&result, Err(Error::Store)) {
                    guard.clear();
                }
            }
            result
        })
        .await
        .map_err(|_| Error::Store)?;
    };
    if !allow_once {
        return Err(Error::Denied("Bu istek için ayrı ağ izni gerekli."));
    }
    title_check(&title, &version)?;
    let target = web::address(&url, true)?;
    let app = App::open(&home)?;
    let (claimed, previous) = {
        let archive = Archive::new(&app, &root)?;
        let mut cat = archive.load()?;
        if project != archive.project || revision != cat.revision {
            return Err(STALE);
        }
        let previous = replace
            .as_ref()
            .map(|id| cat.source(id).cloned())
            .transpose()?;
        if previous
            .as_ref()
            .is_some_and(|s| s.url.as_deref() != Some(target.as_str()))
        {
            return Err(Error::Denied(
                "Yenileme adresi kaynağın adresiyle uyuşmuyor.",
            ));
        }
        if previous.is_none() && cat.sources.len() >= MAX_SOURCES {
            return Err(LIMIT);
        }
        archive.save(&mut cat)?;
        (cat.revision, previous)
    };
    let response = web::fetch(target, previous.as_ref()).await?;
    tokio::task::spawn_blocking(move || {
        let mut cache = cache
            .try_lock()
            .map_err(|_| Error::Conflict("Arşiv işlemi sürüyor."))?;
        let archive = Archive::new(&app, &root)?;
        let mut cat = archive.load()?;
        if project != archive.project || claimed != cat.revision {
            return Err(STALE);
        }
        if let Some(document) = response {
            let (mut src, text) = prepare(title, version, Some(url), document.body, "web")?;
            src.etag = document.etag;
            src.last_modified = document.modified;
            archive.commit(&mut cat, &mut cache, replace.as_deref(), Some((src, text)))
        } else {
            let id = replace.ok_or(STALE)?;
            let src = cat.sources.iter_mut().find(|s| s.id == id).ok_or(STALE)?;
            archive.read(src)?;
            src.observed_ms = now()?;
            archive.save(&mut cat)?;
            Ok(archive.view(&cat))
        }
    })
    .await
    .map_err(|_| Error::Store)?
}
