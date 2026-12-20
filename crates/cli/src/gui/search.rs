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
    docs: BTreeMap<String, Document>,
}

struct Document {
    raw: String,
    folded: String,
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

fn query_terms(text: &str) -> Result<Vec<String>> {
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
            if !bytes.contains(&0)
                && let Ok(raw) = String::from_utf8(bytes)
            {
                self.docs.insert(
                    path,
                    Document {
                        folded: fold(&raw),
                        raw,
                    },
                );
            }
        }
        self.files = scan.files;

        let mut best = BTreeSet::new();
        let mut truncated = false;
        let mut add = |rank, path, line| {
            best.insert((Reverse(rank), path, line));
            if best.len() > MAX_RESULTS {
                best.pop_last();
                truncated = true;
            }
        };
        for (path, doc) in &self.docs {
            let mut matched = false;
            if doc.folded.contains(&terms[0]) {
                for (n, line) in doc.folded.lines().enumerate() {
                    if let Some(rank) = score(line, &phrase, &terms) {
                        add(rank, path, n + 1);
                        matched = true;
                    }
                }
            }
            if !matched && !doc.raw.is_empty() && score(&fold(path), &phrase, &terms).is_some() {
                add(1, path, 1);
            }
        }
        let mut hits = Vec::with_capacity(best.len());
        for (Reverse(rank), path, line) in best {
            let original = self.docs[path].raw.lines().nth(line - 1).unwrap_or("");
            let excerpt: String = original.trim().chars().take(240).collect();
            hits.push(json!({
                "path":path, "line":line, "digest":self.files[path].version.digest,
                "excerpt":excerpt, "path_only":rank == 1,
            }));
        }
        Ok(json!({
            "hits":hits, "truncated":truncated,
            "indexed_files":self.docs.len(), "reindexed_files":changed,
            "snapshot_digest":scan.snapshot.digest
        }))
    }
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
