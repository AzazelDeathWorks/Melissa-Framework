pub(crate) mod hybrid;
use super::{Archive, Catalog, Error, Result, Source, Value, json};
use rusqlite::{Connection, params};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub(super) const MAX_PASSAGES: usize = 120_000;
const CHUNK: usize = 2048;
const PAGE: usize = 10;
const RANK_WINDOW: usize = 40;

#[derive(Clone, Copy)]
struct Mark {
    source: u16,
    begin: u32,
    len: u16,
    line: u32,
}
struct Index {
    key: String,
    db: Connection,
    marks: Vec<Mark>,
    vectors: Option<Arc<hybrid::Bank>>,
}
#[derive(Default)]
pub(crate) struct Cache {
    index: Option<Index>,
    touched: Option<Instant>,
    armed: bool,
    running: std::sync::Weak<()>,
}
impl Drop for Cache {
    fn drop(&mut self) {
        self.clear();
    }
}
impl Cache {
    pub(crate) fn clear(&mut self) {
        self.running = Default::default();
        let Some(index) = self.index.take() else {
            return;
        };
        self.touched = None;
        drop(index);
        // SQLite frees individual pages. glibc can otherwise keep nearly
        // the entire closed index resident in the blocking worker's arena.
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        {
            // SAFETY: glibc documents malloc_trim as MT-safe. No pointers
            // are passed, and the allocator only releases unused pages.
            unsafe {
                libc::malloc_trim(0);
            }
        }
    }
    // One dormant timer per used cache. Closing a browser without a release
    // request must not keep a private index resident for the server lifetime.
    pub(super) fn arm(&mut self, owner: &Arc<Mutex<Self>>, ttl: Duration) {
        if self.index.is_none() {
            return;
        }
        self.touched = Some(Instant::now());
        if self.armed {
            return;
        }
        self.armed = true;
        let weak = Arc::downgrade(owner);
        tokio::spawn(async move {
            let mut delay = ttl;
            loop {
                tokio::time::sleep(delay).await;
                let Some(owner) = weak.upgrade() else { break };
                let Ok(Some(next)) = tokio::task::spawn_blocking(move || {
                    let mut cache = owner.lock().ok()?;
                    if let Some(elapsed) = cache.touched.map(|t| t.elapsed())
                        && elapsed < ttl
                    {
                        return Some(ttl - elapsed);
                    }
                    cache.clear();
                    cache.armed = false;
                    None
                })
                .await
                else {
                    break;
                };
                delay = next;
            }
        });
    }
    fn prepare(&mut self, archive: &Archive, cat: &Catalog) -> Result<bool> {
        let key = index_key(archive, cat)?;
        let cold = self.index.as_ref().is_none_or(|i| i.key != key);
        if cold {
            self.clear();
            self.index = Some(Index::build(key, archive, cat)?);
        }
        Ok(cold)
    }
    pub(super) fn search(
        &mut self,
        archive: &Archive,
        cat: &Catalog,
        query: &str,
    ) -> Result<Value> {
        let terms = query_terms(query)?;
        let cold = self.prepare(archive, cat)?;
        let index = self.index.as_ref().ok_or(Error::Store)?;
        let hits = index.search(archive, cat, &terms, &[])?;
        Ok(json!({"hits":hits,"cold":cold,"passages":index.marks.len(),
            "revision":cat.revision,"project":archive.project,"network_calls":0,"model_calls":0}))
    }
}

// One-shot authorizations advance the revision even without an edit.
// Keep the warm index only if every selected source and its order are identical.
fn index_key(archive: &Archive, cat: &Catalog) -> Result<String> {
    Ok(crate::digest(&crate::app::bytes(&(
        &archive.project,
        &cat.sources,
    ))?))
}

fn db_error(_: rusqlite::Error) -> Error {
    Error::Unavailable("Bellekteki arama dizini oluşturulamadı.")
}
fn normalize(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    s.chars()
        .map(|c| match c {
            'I' | 'İ' | 'ı' => 'i',
            _ => c,
        })
        .flat_map(char::to_lowercase)
        .collect()
}
fn tokens(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_alphanumeric() && !matches!(c, '.' | '-' | '_'))
        .map(|s| s.trim_matches(['.', '-', '_']))
        .filter(|s| !s.is_empty())
}
// Preserve punctuation inside versions, file names, symbols and error codes.
// SQLite's default tokenizer would otherwise confuse 1.2.3 with 1-2-3.
fn numeric_version(s: &str) -> Option<&str> {
    let number = s.strip_prefix('v').unwrap_or(s);
    let fields = number.split('.');
    let valid = fields
        .clone()
        .all(|t| !t.is_empty() && t.bytes().all(|c| c.is_ascii_digit()));
    (valid && matches!(fields.count(), 2 | 3)).then_some(number)
}
fn literal(s: &str) -> String {
    let s = numeric_version(s).unwrap_or(s);
    if s.contains(['.', '-', '_']) {
        format!("mfexact{}", &blake3::hash(s.as_bytes()).to_hex()[..24])
    } else {
        s.to_owned()
    }
}
fn searchable(s: &str) -> String {
    let mut folded = normalize(s);
    let mut extra = String::new();
    for t in tokens(&folded).filter(|t| t.contains(['.', '-', '_'])) {
        extra.push(' ');
        extra.push_str(&literal(t));
    }
    folded.push_str(&extra);
    folded
}

fn query_terms(query: &str) -> Result<Vec<String>> {
    if query.len() > 320 || query.chars().any(char::is_control) {
        return Err(Error::Usage(
            "Sorgu tek satırda en fazla 320 bayt olabilir.",
        ));
    }
    let normalized = normalize(query);
    let mut terms = Vec::new();
    for term in tokens(&normalized) {
        if matches!(
            term,
            "the"
                | "is"
                | "of"
                | "in"
                | "an"
                | "how"
                | "what"
                | "to"
                | "does"
                | "where"
                | "do"
                | "can"
                | "i"
                | "a"
                | "ve"
                | "ile"
                | "bu"
                | "bir"
                | "ne"
                | "nedir"
                | "nasıl"
                | "nasil"
                | "nerede"
                | "mi"
                | "mı"
                | "için"
                | "yapılır"
                | "yapilir"
        ) {
            continue;
        }
        if !terms.iter().any(|s| s == term) {
            terms.push(term.to_owned());
        }
    }
    if terms.is_empty() {
        terms = tokens(&normalized).map(str::to_owned).collect();
    }
    if terms.is_empty() || terms.len() > 12 {
        return Err(Error::Usage("1 ile 12 arasında arama terimi gir."));
    }
    Ok(terms)
}

// Small offline vocabulary for common developer concepts. This is a
// lexical expansion, never presented as a neural embedding model.
fn synonyms(word: &str) -> &'static [&'static str] {
    // A tool name is more specific than its category. Include examples when
    // looking for a category, but never expand one named tool into another.
    if matches!(
        word,
        "derleyici" | "derleyiciler" | "compiler" | "compilers"
    ) {
        return &[
            "derleyici",
            "derleyiciler",
            "compiler",
            "compilers",
            "gcc",
            "clang",
            "rustc",
        ];
    }
    const GROUPS: &[&[&str]] = &[
        &["yerel", "local"],
        &["uzak", "remote"],
        &["aç", "açilir", "açma", "open", "opening"],
        &["kapat", "kapatma", "close", "closing"],
        &["bağimlilik", "bağimliliklar", "dependency", "dependencies"],
        &["çevrimdişi", "offline"],
        &["çevrimiçi", "online"],
        &["indir", "indirme", "download", "downloads"],
        &["kaldir", "kaldirma", "uninstall", "uninstalling"],
        &["günlük", "günlükler", "log", "logs"],
        &["satir", "line"],
        &["komut", "komutlar", "command", "commands"],
        &["örnek", "örnekler", "example", "examples"],
        &["kaynak", "source"],
        &["yol", "path"],
        &["ekle", "add"],
        &["hata", "hatasi", "hatalar", "error", "errors", "exception"],
        &[
            "izin",
            "izinler",
            "izni",
            "yetki",
            "permission",
            "permissions",
        ],
        &["güncelleme", "güncelle", "update", "upgrade"],
        &["yedek", "yedekleme", "backup"],
        &["yükleme", "kurulum", "kur", "install", "installation"],
        &["geri", "restore", "recovery", "kurtarma"],
        &["dosya", "dosyasi", "file", "files"],
        &["klasör", "dizin", "folder", "directory"],
        &["bağlanti", "bağlantisi", "connection", "connect"],
        &["bellek", "hafiza", "memory", "ram"],
        &["önbellek", "cache", "caching"],
        &["anahtar", "anahtari", "key", "keys"],
        &["belge", "belgeler", "document", "documentation"],
        &["arama", "ara", "search", "find"],
        &["güvenlik", "security"],
        &["sürüm", "sürümü", "version", "release"],
        &["iptal", "cancel", "cancellation"],
        &["parola", "şifre", "password"],
        &["zaman", "time"],
        &["ağ", "network"],
        &["başlatma", "başlat", "startup", "start"],
        &["işlem", "process"],
        &["test", "testler", "tests"],
        &["derleme", "build", "compile"],
        &["ayarlar", "settings", "configuration"],
        &["süre", "timeout", "aşimi"],
        &["görev", "task", "job"],
        &["kilit", "lock", "locking"],
    ];
    GROUPS
        .iter()
        .find(|g| g.contains(&word))
        .copied()
        .unwrap_or_default()
}
// Conservative noun expansion on the query side only. Never stem filenames,
// codes or versions, and do not turn unrelated English words into stems.
fn plural_pair(term: &str) -> Option<String> {
    let root = term
        .strip_suffix("ler")
        .or_else(|| term.strip_suffix("lar"))
        .unwrap_or(term);
    if !root.chars().all(char::is_alphabetic) || root.chars().count() < 3 {
        return None;
    }
    // Turkish dotted and dotless i share a search key. Prefer the known
    // suffix for common folded roots where the original vowel was lost.
    let known = matches!(
        root,
        "ayar"
            | "anahtar"
            | "dosya"
            | "hata"
            | "kaynak"
            | "komut"
            | "uygulama"
            | "parola"
            | "kullanici"
            | "kural"
            | "yol"
            | "kanal"
            | "belge"
            | "izin"
            | "yedek"
            | "bilgi"
            | "paket"
            | "model"
            | "satir"
            | "veri"
            | "girdi"
            | "dizin"
            | "bellek"
            | "test"
            | "ileti"
            | "ekip"
            | "tanim"
            | "sunucu"
            | "istemci"
            | "proje"
            | "kilit"
            | "mesaj"
            | "cihaz"
            | "oturum"
            | "depo"
            | "liste"
            | "hizmet"
            | "kitap"
            | "etiket"
            | "sistem"
            | "alan"
            | "kart"
            | "tablo"
    );
    if !known && !root.contains(['ç', 'ğ', 'ö', 'ş', 'ü']) {
        return None;
    }
    let last_vowel = root.chars().rev().find(|c| "aeioöuü".contains(*c))?;
    let suffix = if "aou".contains(last_vowel)
        || matches!(
            root,
            "satir" | "bağlanti" | "bağimlilik" | "kullanici" | "çikti" | "tanim"
        ) {
        "lar"
    } else {
        "ler"
    };
    if root == term {
        Some(format!("{root}{suffix}"))
    } else if term.ends_with(suffix) {
        Some(root.to_owned())
    } else {
        None
    }
}

fn alternatives(term: &str) -> Vec<String> {
    let mut variants = vec![term.to_owned()];
    let form = plural_pair(term);
    let mut group = synonyms(term);
    if let Some(other) = form {
        if group.is_empty() {
            group = synonyms(&other);
        }
        variants.push(other);
    }
    for &name in group {
        if !variants.iter().any(|v| v == name) {
            variants.push(name.to_owned());
        }
    }
    variants
}
fn expression(terms: &[Vec<String>], expand: bool) -> String {
    let mut out = String::new();
    for variants in terms {
        if !out.is_empty() {
            out.push_str(" AND ");
        }
        let group = expand && variants.len() > 1;
        if group {
            out.push('(');
        }
        for (i, term) in variants.iter().enumerate() {
            if i > 0 {
                out.push_str(" OR ");
            }
            out.push('"');
            out.push_str(&literal(term));
            out.push('"');
            if !group {
                break;
            }
        }
        if group {
            out.push(')');
        }
    }
    out
}

/// Blank lines delimit short paragraphs. Split long paragraphs at a line
/// break where possible. Every stored byte position is in the original text.
fn chunks(text: &str, mut emit: impl FnMut(usize, usize, u32) -> Result) -> Result {
    let mut begin = 0;
    let mut cursor = 0;
    let mut first = 1;
    for (line, raw) in (1..).zip(text.split_inclusive('\n')) {
        let blank = raw.trim().is_empty();
        if cursor > begin && (blank || cursor + raw.len() - begin > CHUNK || raw.starts_with("# "))
        {
            emit(begin, cursor, first)?;
            begin = cursor;
            first = line;
        }
        cursor += raw.len();
        if blank {
            begin = cursor;
            first = line + 1;
        }
        while cursor - begin > CHUNK {
            let mut stop = begin + CHUNK;
            while !text.is_char_boundary(stop) {
                stop -= 1;
            }
            emit(begin, stop, first)?;
            begin = stop;
        }
    }
    if cursor > begin {
        emit(begin, cursor, first)?;
    }
    Ok(())
}

pub(super) fn count(text: &str) -> Result<usize> {
    let mut n = 0;
    chunks(text, |_, _, _| {
        n += 1;
        Ok(())
    })?;
    Ok(n)
}
impl Index {
    fn build(key: String, archive: &Archive, cat: &Catalog) -> Result<Self> {
        let mut db = Connection::open_in_memory().map_err(db_error)?;
        db.execute_batch("PRAGMA temp_store=MEMORY;
            PRAGMA journal_mode=MEMORY;
            PRAGMA max_page_count=16384;
            CREATE VIRTUAL TABLE docs USING fts5(title,version,body,content='',tokenize='unicode61 remove_diacritics 0');").map_err(db_error)?;
        let count = cat.sources.iter().try_fold(0usize, |total, s| {
            total
                .checked_add(s.passages)
                .filter(|n| *n <= MAX_PASSAGES)
                .ok_or(Error::Store)
        })?;
        let mut marks = Vec::with_capacity(count);
        let tx = db.transaction().map_err(db_error)?;
        {
            let mut insert = tx
                .prepare("INSERT INTO docs(rowid,title,version,body) VALUES(?,?,?,?)")
                .map_err(db_error)?;
            for (n, src) in cat.sources.iter().enumerate() {
                let text = archive.read(src)?;
                let title = searchable(&src.title);
                let version = searchable(&src.version);
                chunks(&text, |begin, end, line| {
                    if marks.len() >= MAX_PASSAGES {
                        return Err(Error::Usage("120.000 metin parçası sınırı aşıldı."));
                    }
                    marks.push(Mark {
                        source: n as u16,
                        begin: begin as u32,
                        len: u16::try_from(end - begin).map_err(|_| Error::Store)?,
                        line,
                    });
                    insert
                        .execute(params![
                            marks.len() as i64,
                            &title,
                            &version,
                            searchable(&text[begin..end])
                        ])
                        .map_err(db_error)?;
                    Ok(())
                })?;
            }
        }
        if marks.len() != count {
            return Err(Error::Store);
        }
        tx.commit().map_err(db_error)?;
        Ok(Self {
            key,
            db,
            marks,
            vectors: None,
        })
    }
    fn rank(&self, query: &str) -> Result<Vec<usize>> {
        let mut stmt=self.db.prepare("SELECT rowid FROM docs WHERE docs MATCH ?1 ORDER BY bm25(docs,2.5,5.0,1.0),rowid LIMIT ?2").map_err(db_error)?;
        let matches = stmt
            .query_map(params![query, RANK_WINDOW as i64], |row| {
                row.get::<_, usize>(0)
            })
            .map_err(db_error)?;
        matches.map(|v| v.map_err(db_error)).collect()
    }
    fn search(
        &self,
        archive: &Archive,
        cat: &Catalog,
        terms: &[String],
        semantic: &[(usize, i32)],
    ) -> Result<Vec<Value>> {
        let variants: Vec<_> = terms.iter().map(|term| alternatives(term)).collect();
        let exact = expression(&variants, false);
        let expanded = expression(&variants, true);
        let mut scores: BTreeMap<usize, (u64, bool)> = BTreeMap::new();
        for (query, weight) in [(&exact, 2), (&expanded, 1)] {
            if weight == 1 && exact == expanded {
                break;
            }
            for (rank, row) in self.rank(query)?.into_iter().enumerate() {
                let entry = scores.entry(row).or_default();
                entry.0 += weight * 1_000_000 / (61 + rank as u64);
                entry.1 |= weight == 2;
            }
        }
        // The top semantic matches participate in reciprocal rank fusion.
        // Direct matches always carry two votes and cannot be displaced by
        // a semantic-only match for a similar but different identifier.
        let mut distances = BTreeMap::new();
        for (rank, &(row, similarity)) in semantic.iter().enumerate() {
            let entry = scores.entry(row).or_default();
            distances.insert(row, (similarity, entry.0 != 0));
            entry.0 += 1_000_000 / (61 + rank as u64);
        }
        let mut sorted: Vec<_> = scores.into_iter().collect();
        sorted.sort_unstable_by_key(|(id, (score, _))| (std::cmp::Reverse(*score), *id));
        let mut hits = Vec::new();
        let mut seen = BTreeSet::new();
        let mut previous = None;
        for (row, (_, direct)) in sorted {
            let mark = self
                .marks
                .get(row.checked_sub(1).ok_or(Error::Store)?)
                .ok_or(Error::Store)?;
            let src = cat.sources.get(mark.source as usize).ok_or(Error::Store)?;
            // A historical reference in the body cannot turn a different
            // numbered edition into evidence for the requested release.
            let edition = normalize(&src.version);
            if let Some(number) = numeric_version(&edition)
                && terms
                    .iter()
                    .filter_map(|t| numeric_version(t))
                    .any(|q| q != number)
            {
                continue;
            }
            if previous.as_ref().is_none_or(|(id, _)| *id != mark.source) {
                previous = Some((mark.source, archive.read(src)?));
            }
            let (_, text) = previous.as_ref().ok_or(Error::Store)?;
            let original = text
                .get(mark.begin as usize..mark.begin as usize + usize::from(mark.len))
                .ok_or(Error::Store)?;
            let similarity = distances.get(&row);
            // Preserve hard constraints on codes, paths and versions even
            // when a dense search would otherwise offer a related result.
            if matches!(similarity, Some((_, false)))
                && !hybrid::has_identifiers(src, original, terms)
            {
                continue;
            }
            if !seen.insert((crate::digest(original.trim().as_bytes()), &src.version)) {
                continue;
            }
            let (skip, within, quote) = best_excerpt(original, &variants);
            let offset = mark.begin as usize + within;
            let mut hit = json!({"id":src.id,"digest":src.digest,"title":src.title,"version":src.version,"url":src.url,
                "offset":offset,"line":mark.line+skip as u32,"excerpt":quote,"direct":direct,"observed_ms":src.observed_ms});
            if let Some(&(cosine, lexical)) = similarity {
                hit["similarity_milli"] = json!(cosine);
                hit["lexical"] = json!(lexical);
            }
            hits.push(hit);
            if hits.len() == PAGE {
                break;
            }
        }
        Ok(hits)
    }
}

// Keep the matched token in view, including matches at the end of a
// long non-ASCII line. Folded byte offsets cannot index the original.
fn best_excerpt<'a>(passage: &'a str, terms: &[Vec<String>]) -> (usize, usize, &'a str) {
    let mut best = None;
    let mut cursor = 0;
    for (n, raw) in passage.split_inclusive('\n').enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            cursor += raw.len();
            continue;
        }
        let mut matched = 0u16;
        let mut first = None;
        for token in tokens(line) {
            let t = normalize(token);
            for (i, term) in terms.iter().enumerate() {
                if term.contains(&t) {
                    matched |= 1 << i;
                    first.get_or_insert(token.as_ptr() as usize - line.as_ptr() as usize);
                }
            }
        }
        let score = matched.count_ones();
        if best.is_none_or(|(s, _, _, _)| score > s) {
            let anchor = first.unwrap_or(0);
            let start = line[..anchor]
                .char_indices()
                .rev()
                .nth(79)
                .map_or(0, |(i, _)| i);
            let tail = &line[start..];
            let end = tail.char_indices().nth(320).map_or(tail.len(), |(i, _)| i);
            let offset = cursor + raw.len() - raw.trim_start().len() + start;
            best = Some((score, n, offset, &tail[..end]));
        }
        cursor += raw.len();
    }
    best.map_or((0, 0, ""), |(_, line, offset, quote)| (line, offset, quote))
}

pub(super) fn excerpt(src: &Source, text: &str, offset: usize) -> Result<Value> {
    if offset >= text.len() || !text.is_char_boundary(offset) {
        return Err(Error::Usage("Alıntı konumu geçersiz."));
    }
    let line = text[..offset].bytes().filter(|&b| b == b'\n').count() + 1;
    let mut end = (offset + 4096).min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    Ok(
        json!({"source":src,"line":line,"offset":offset,"text":&text[offset..end],
        "next":(end<text.len()).then_some(end)}),
    )
}
