//! Project-local lexical index. Retained in memory for this workspace only.
//! Reading a match uses the repository's path policy again, not this cache.
use crate::{Error, Result};
use melissa_repository::{Limits, Repository, snapshot::IndexedFileVersion};
use serde_json::{Value, json};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::atomic::AtomicBool,
};

const MAX_RESULTS: usize = 40;

#[derive(Default)]
pub(super) struct Index {
    files: BTreeMap<String, IndexedFileVersion>,
    // One compact search representation, independent of the original bytes.
    docs: BTreeMap<String, Box<str>>,
}

fn fold(s: &str) -> String {
    // Permit both code-style ASCII and Turkish keyboard spellings.
    s.chars()
        .map(|c| match c {
            'I' | 'İ' | 'ı' => 'i',
            _ => c,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

pub(crate) fn query_terms(text: &str) -> Result<Vec<String>> {
    if text.len() > 256 || text.chars().any(char::is_control) {
        return Err(Error::Usage("Tek satırda en fazla 256 bayt ara."));
    }
    let terms: Vec<_> = text.split_whitespace().map(fold).collect();
    if terms.is_empty() || terms.len() > 8 {
        return Err(Error::Usage("Arama için 1 ile 8 arasında terim gir."));
    }
    Ok(terms)
}

fn score(line: &str, phrase: &str, terms: &[String]) -> Option<u8> {
    if line.contains(phrase) {
        if line.trim() == phrase {
            return Some(5);
        }
        if line
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|word| word == phrase)
        {
            return Some(4);
        }
        return Some(3);
    }
    (terms.len() > 1 && terms.iter().all(|term| line.contains(term))).then_some(2)
}

impl Index {
    pub(super) fn search(&mut self, root: &Path, query: &str) -> Result<Value> {
        let terms = query_terms(query)?;
        let phrase = terms.join(" ");
        let repo = Repository::open(
            root,
            Limits {
                max_total_bytes: 32 * 1024 * 1024,
                max_files: 20_000,
                ..Limits::default()
            },
            vec![],
        )?;
        // Recheck every file on hosts without a verified journal. The scanner
        // rejects inconsistent snapshots and includes only visible paths.
        let scan = repo.scan_index(&self.files, &AtomicBool::new(false))?;
        self.docs.retain(|path, _| scan.files.contains_key(path));
        let changed = scan.changed_bytes.len();
        for (path, bytes) in scan.changed_bytes {
            self.docs.remove(&path);
            if let Some(text) = fold_document(bytes) {
                self.docs.insert(path, text.into_boxed_str());
            }
        }
        self.files = scan.files;
        let mut best = Matches::<MAX_RESULTS>::default();
        for (path, doc) in &self.docs {
            best.visit(path, doc, &phrase, &terms);
        }
        let hits = best.excerpts(&repo, |file| file == &self.files[&file.path].version)?;
        let truncated = best.truncated;
        let retained: usize = self.docs.values().map(|text| text.len()).sum();
        Ok(json!({
            "hits":hits, "truncated":truncated,
            "indexed_files":self.docs.len(), "reindexed_files":changed,
            "retained_text_bytes":retained,"snapshot_digest":scan.snapshot.digest
        }))
    }
}

fn fold_document(bytes: Vec<u8>) -> Option<String> {
    if bytes.contains(&0) {
        return None;
    }
    let mut raw = String::from_utf8(bytes).ok()?;
    if raw.is_ascii() {
        raw.make_ascii_lowercase();
        Some(raw)
    } else {
        Some(fold(&raw))
    }
}

#[derive(Default)]
struct Matches<const LIMIT: usize> {
    rows: BTreeSet<(Reverse<u8>, String, usize)>,
    truncated: bool,
}
impl<const LIMIT: usize> Matches<LIMIT> {
    fn add(&mut self, rank: u8, path: &str, line: usize) {
        if self.rows.len() == LIMIT {
            self.truncated = true;
            if let Some((worst, name, n)) = self.rows.last()
                && (Reverse(rank), path, line) >= (*worst, name.as_str(), *n)
            {
                return;
            }
            self.rows.pop_last();
        }
        self.rows.insert((Reverse(rank), path.to_owned(), line));
    }
    fn visit(&mut self, path: &str, doc: &str, phrase: &str, terms: &[String]) {
        let mut matched = false;
        if doc.contains(&terms[0]) {
            for (n, line) in doc.lines().enumerate() {
                if let Some(rank) = score(line, phrase, terms) {
                    self.add(rank, path, n + 1);
                    matched = true;
                }
            }
        }
        if !matched && !doc.is_empty() && score(&fold(path), phrase, terms).is_some() {
            self.add(1, path, 1);
        }
    }
    fn excerpts(
        &self,
        repo: &Repository,
        valid: impl Fn(&melissa_repository::snapshot::FileVersion) -> bool,
    ) -> Result<Vec<Value>> {
        // Keep only hits. Reopen each matching file once and check its
        // identity and content before returning any original text.
        let mut hits = vec![Value::Null; self.rows.len()];
        let mut wanted: BTreeMap<String, BTreeMap<usize, (usize, u8)>> = BTreeMap::new();
        for (position, (Reverse(rank), path, line)) in self.rows.iter().cloned().enumerate() {
            wanted
                .entry(path)
                .or_default()
                .insert(line, (position, rank));
        }
        for (path, mut lines) in wanted {
            let (version, raw) = repo.read(&path)?;
            if !valid(&version) {
                return Err(Error::Conflict(
                    "Arama sırasında dosya değişti. Yeniden ara.",
                ));
            }
            let text = std::str::from_utf8(&raw).map_err(|_| Error::Repository)?;
            for (n, original) in text.lines().enumerate() {
                let line = n + 1;
                if let Some((position, rank)) = lines.remove(&line) {
                    let excerpt: String = original.trim().chars().take(240).collect();
                    hits[position] = json!({
                        "path":path,"line":line,"digest":version.digest,
                        "excerpt":excerpt, "path_only":rank==1,
                    });
                    if lines.is_empty() {
                        break;
                    }
                }
            }
            if !lines.is_empty() {
                return Err(Error::Conflict("Arama sonucu güncel değil. Yeniden ara."));
            }
        }
        Ok(hits)
    }
}

/// One-shot agents do not need a persistent copy of every file. Ranking
/// and verified original excerpts are identical to the interactive index.
pub(crate) fn search_once(repo: &Repository, query: &str) -> Result<Value> {
    stream::<5>(repo, query)
}

/// Optional code results in the archive must not retain another full index.
pub(super) fn transient(root: &Path, query: &str) -> Result<Value> {
    let repo = Repository::open(
        root,
        Limits {
            max_total_bytes: 32 * 1024 * 1024,
            max_files: 20_000,
            ..Limits::default()
        },
        vec![],
    )?;
    let mut value = stream::<MAX_RESULTS>(&repo, query)?;
    value["truncated"] = value["more"].clone();
    Ok(value)
}

fn stream<const N: usize>(repo: &Repository, query: &str) -> Result<Value> {
    let terms = query_terms(query)?;
    let phrase = terms.join(" ");
    let (snapshot, best) = repo.fold_snapshot(
        &AtomicBool::new(false),
        Matches::<N>::default(),
        |best, path, bytes| {
            if let Some(doc) = fold_document(bytes) {
                best.visit(path, &doc, &phrase, &terms);
            }
        },
    )?;
    let hits = best.excerpts(repo, |file| snapshot.files.contains(file))?;
    Ok(json!({"snapshot_digest":snapshot.digest,"hits":hits,"more":best.truncated,"model_calls":0}))
}

/// The numbered viewer is also useful for matches beyond the normal file preview.
/// Clip very long lines, and never slice a UTF-8 code point in half.
pub(super) fn context(text: &str, line: usize) -> Result<Value> {
    let start = line.saturating_sub(5).max(1);
    let lines: Vec<_> = text
        .lines()
        .skip(start - 1)
        .take(11)
        .map(|s| s.chars().take(1024).collect::<String>())
        .collect();
    if line < start || line - start >= lines.len() {
        return Err(Error::Usage("Satır bulunamadı."));
    }
    Ok(json!({"start":start, "line":line, "lines":lines}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compact_index_keeps_one_text_and_returns_ranked_original_excerpts() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let mut index = Index::default();
        let text = "NOT: İŞLEM\nİŞLEM\nİşlem sürüyor\n";
        let ascii = "TEST A\nTEST B\n";
        std::fs::write(root.join("ornek.txt"), text).unwrap();
        std::fs::write(root.join("test.txt"), ascii).unwrap();
        let view = index.search(&root, "işlem").unwrap();
        assert_eq!(view["retained_text_bytes"], fold(text).len() + ascii.len());
        assert_eq!(view["hits"][0]["line"], 2);
        assert_eq!(view["hits"][0]["excerpt"], "İŞLEM");
        assert_eq!(view["hits"][1]["excerpt"], "NOT: İŞLEM");
        let repo = Repository::open(&root, Limits::default(), vec![]).unwrap();
        assert_eq!(search_once(&repo, "işlem").unwrap()["hits"], view["hits"]);
        assert_eq!(transient(&root, "işlem").unwrap()["hits"], view["hits"]);
        let second = index.search(&root, "test").unwrap();
        assert_eq!(second["reindexed_files"], 0);
        assert_eq!(second["hits"][1]["excerpt"], "TEST B");
        std::fs::remove_file(root.join("ornek.txt")).unwrap();
        let third = index.search(&root, "işlem").unwrap();
        assert_eq!(third["retained_text_bytes"], ascii.len());
        assert_eq!(third["hits"], json!([]));
    }
}
