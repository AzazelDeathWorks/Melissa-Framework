//! Opt-in dense retrieval. No provider credentials, DNS, proxies or redirects.
//! Only selected archive bodies and the query cross the loopback boundary.
use super::{
    Archive, Cache, Catalog, Error, Index, RANK_WINDOW, Result, Value, json, literal, normalize,
    numeric_version, query_terms, tokens,
};
use crate::{
    app::{App, bytes, decode},
    digest,
    library::{STALE, Source},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use zeroize::Zeroizing;

const UNAVAILABLE: Error =
    Error::Unavailable("Yerel arama modeli yanıt vermedi. Başka modele geçilmedi.");
const INVALID: Error = Error::Verification(
    "Yerel arama modelinin kimliği, vektörleri veya kullanım bilgisi doğrulanamadı.",
);
const DENIED: Error = Error::Denied(
    "Yerel arama için Ayarlar'da model kullanımını ve bu sorguda belge erişimini onayla.",
);
const SCOPE: Error =
    Error::Usage("Anlam araması için 1–16 belge, en fazla 512 parça ve 128 KiB seç.");
const MAX_DIM: usize = 2048;
const BATCH: usize = 8;

#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
#[serde(rename_all = "snake_case")]
enum Format {
    Qwen3,
    BgeM3,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Options {
    port: u16,
    model: String,
    format: Format,
    sources: Vec<String>,
    allow_local: bool,
    min_similarity_milli: u16,
}
impl Options {
    fn validate(&self) -> Result {
        if !self.allow_local {
            return Err(DENIED);
        }
        if self.port < 1024
            || self.model.is_empty()
            || self.model.len() > 128
            || !self
                .model
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_./:".contains(&c))
            || !(100..=1000).contains(&self.min_similarity_milli)
        {
            return Err(Error::Usage(
                "Yerel bağlantı noktası, model kimliği veya benzerlik eşiği geçersiz.",
            ));
        }
        if !(1..=16).contains(&self.sources.len())
            || self.sources.iter().collect::<BTreeSet<_>>().len() != self.sources.len()
        {
            return Err(SCOPE);
        }
        Ok(())
    }
    fn select(&self, mut cat: Catalog) -> Result<Catalog> {
        cat.sources.retain(|src| self.sources.contains(&src.id));
        if cat.sources.len() != self.sources.len() {
            return Err(STALE);
        }
        let count = cat
            .sources
            .iter()
            .try_fold(0usize, |n, s| n.checked_add(s.passages).ok_or(SCOPE))?;
        if cat.volume() > 128 * 1024 || !(1..=512).contains(&count) {
            return Err(SCOPE);
        }
        Ok(cat)
    }
    fn query(&self, query: &str) -> String {
        match self.format {
            Format::Qwen3 => format!(
                "Instruct: Given a user query, retrieve relevant passages that answer the query\nQuery:{query}"
            ),
            Format::BgeM3 => query.to_owned(),
        }
    }
}

// Per-vector symmetric quantization. The scale cancels out in cosine
// similarity. At most 2048 * 127 * 127, safely within an i32 accumulator.
struct Vector {
    data: Zeroizing<Vec<i8>>,
    inv_norm: f32,
}
impl Vector {
    fn encode(values: &[f32], dim: usize) -> Result<Self> {
        if values.len() != dim
            || !(8..=MAX_DIM).contains(&dim)
            || values.iter().any(|v| !v.is_finite())
        {
            return Err(INVALID);
        }
        let max = values.iter().map(|v| v.abs()).fold(0f32, f32::max);
        if max < f32::MIN_POSITIVE {
            return Err(INVALID);
        }
        let data = Zeroizing::new(
            values
                .iter()
                .map(|&v| (v / max * 127.).round() as i8)
                .collect::<Vec<_>>(),
        );
        let square: i32 = data.iter().map(|&v| i32::from(v).pow(2)).sum();
        if square == 0 {
            return Err(INVALID);
        }
        Ok(Self {
            data,
            inv_norm: (square as f32).sqrt().recip(),
        })
    }
    fn cosine(&self, other: &Self) -> Result<f32> {
        if self.data.len() != other.data.len() {
            return Err(INVALID);
        }
        let dot: i32 = self
            .data
            .iter()
            .zip(other.data.iter())
            .map(|(&a, &b)| i32::from(a) * i32::from(b))
            .sum();
        Ok((dot as f32 * self.inv_norm * other.inv_norm).clamp(-1., 1.))
    }
}

pub(super) struct Bank {
    key: String,
    selection: String,
    anchor: Vector,
    rows: Vec<Vector>,
}
impl Bank {
    fn rank(&self, query: &Vector, threshold: u16) -> Result<Vec<(usize, i32)>> {
        let mut matches = Vec::new();
        for (i, row) in self.rows.iter().enumerate() {
            let score = row.cosine(query)?;
            if score >= threshold as f32 / 1000. {
                matches.push((i + 1, (score * 1000.).round() as i32));
            }
        }
        matches.sort_unstable_by_key(|&(row, score)| (std::cmp::Reverse(score), row));
        matches.truncate(RANK_WINDOW);
        Ok(matches)
    }
}

// Dense similarities must not hallucinate a missing code, path or release.
pub(super) fn has_identifiers(src: &Source, body: &str, terms: &[String]) -> bool {
    let fields = [
        normalize(&src.title),
        normalize(&src.version),
        normalize(body),
    ];
    terms
        .iter()
        .filter(|t| t.contains(['.', '_', '-']) || t.bytes().any(|c| c.is_ascii_digit()))
        .all(|term| {
            fields.iter().any(|field| {
                tokens(field).any(|t| {
                    t == term || (numeric_version(term).is_some() && literal(t) == literal(term))
                })
            })
        })
}

struct Local {
    client: reqwest::Client,
    base: String,
    model: String,
    key: String,
    selection: String,
    dim: usize,
    calls: usize,
    tokens: u64,
}
async fn received(mut resp: reqwest::Response, max: usize) -> Result<Zeroizing<Vec<u8>>> {
    if resp.status() != reqwest::StatusCode::OK {
        return Err(UNAVAILABLE);
    }
    if resp.content_length().is_some_and(|v| v > max as u64) {
        return Err(INVALID);
    }
    let mut raw = Zeroizing::new(Vec::new());
    while let Some(chunk) = resp.chunk().await.map_err(|_| UNAVAILABLE)? {
        if raw.len() + chunk.len() > max {
            return Err(INVALID);
        }
        raw.extend_from_slice(&chunk);
    }
    Ok(raw)
}
impl Local {
    async fn connect(opts: &Options) -> Result<Self> {
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(20))
            .connect_timeout(Duration::from_secs(3))
            .build()
            .map_err(|_| UNAVAILABLE)?;
        let base = format!("http://127.0.0.1:{}/v1", opts.port);
        let response = client
            .get(format!("{base}/models"))
            .send()
            .await
            .map_err(|_| UNAVAILABLE)?;
        let reply: Value = decode(&received(response, 65536).await?).map_err(|_| INVALID)?;
        let entries = reply["data"].as_array().ok_or(INVALID)?;
        if entries.len() != 1 || entries[0]["id"] != opts.model || entries[0]["object"] != "model" {
            return Err(INVALID);
        }
        let meta = &entries[0]["meta"];
        let dim = meta["n_embd"]
            .as_u64()
            .filter(|n| (8..=MAX_DIM as u64).contains(n))
            .ok_or(INVALID)? as usize;
        let selection = digest(&bytes(&(&base, &opts.model, opts.format))?);
        let key = digest(&bytes(&(meta, &selection))?);
        Ok(Self {
            client,
            base,
            model: opts.model.clone(),
            key,
            selection,
            dim,
            calls: 0,
            tokens: 0,
        })
    }
    async fn embed(&mut self, inputs: &[String]) -> Result<Vec<Vector>> {
        #[derive(Deserialize)]
        struct Record {
            index: usize,
            embedding: Vec<f32>,
        }
        #[derive(Deserialize)]
        struct Usage {
            prompt_tokens: u64,
            total_tokens: u64,
        }
        #[derive(Deserialize)]
        struct Payload {
            model: String,
            data: Vec<Record>,
            usage: Usage,
            object: String,
        }
        if inputs.is_empty() || inputs.len() > BATCH {
            return Err(SCOPE);
        }
        let resp = self
            .client
            .post(format!("{}/embeddings", self.base))
            .json(&json!({"model":self.model,"input":inputs,"encoding_format":"float"}))
            .send()
            .await
            .map_err(|_| UNAVAILABLE)?;
        let raw = received(resp, 512 * 1024).await?;
        let payload: Payload = serde_json::from_slice(&raw).map_err(|_| INVALID)?;
        if payload.model != self.model
            || payload.object != "list"
            || payload.data.len() != inputs.len()
            || payload.usage.prompt_tokens != payload.usage.total_tokens
            || !(1..=32768).contains(&payload.usage.prompt_tokens)
        {
            return Err(INVALID);
        }
        self.calls += 1;
        self.tokens += payload.usage.prompt_tokens;
        payload
            .data
            .into_iter()
            .enumerate()
            .map(|(i, row)| {
                if row.index != i {
                    return Err(INVALID);
                }
                Vector::encode(&Zeroizing::new(row.embedding), self.dim)
            })
            .collect()
    }
}

struct Job {
    home: PathBuf,
    root: PathBuf,
    cache: Arc<Mutex<Cache>>,
    project: String,
    revision: u64,
    options: Options,
    ticket: Arc<()>,
}

impl Job {
    // Never keep an archive file lock, SQLite guard or project document
    // across a network await. Check identity, permissions and current data
    // before every batch and again before publishing the result.
    async fn visit<T, F>(self: &Arc<Self>, initial: bool, work: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&Archive, &Catalog, &mut Index, bool) -> Result<T> + Send + 'static,
    {
        let job = self.clone();
        tokio::task::spawn_blocking(move || {
            let app = App::open(&job.home)?;
            let mut guard = job
                .cache
                .try_lock()
                .map_err(|_| Error::Conflict("Arşiv işlemi sürüyor."))?;
            if !crate::console::settings::read(&app)?.api_consent {
                guard.clear();
                return Err(DENIED);
            }
            let archive = Archive::new(&app, &job.root)?;
            let cat = archive.load()?;
            if archive.project != job.project || cat.revision != job.revision {
                return Err(STALE);
            }
            let cat = job.options.select(cat)?;
            let cold = if initial {
                if guard.running.upgrade().is_some() {
                    return Err(Error::Conflict("Başka bir anlam araması sürüyor."));
                }
                let cold = guard.prepare(&archive, &cat)?;
                guard.running = Arc::downgrade(&job.ticket);
                cold
            } else {
                if !guard.running.ptr_eq(&Arc::downgrade(&job.ticket)) {
                    return Err(STALE);
                }
                false
            };
            guard.arm(&job.cache, Duration::from_secs(120));
            let index = guard.index.as_mut().ok_or(STALE)?;
            if index.key != digest(&bytes(&(&archive.project, &cat))?) {
                return Err(STALE);
            }
            work(&archive, &cat, index, cold)
        })
        .await
        .map_err(|_| Error::Store)?
    }
    async fn run(self: Arc<Self>, query: String) -> Result<Value> {
        self.options.validate()?;
        let terms = query_terms(&query)?;
        let (count, cold, previous) = self
            .visit(true, |_, _, index, cold| {
                Ok((index.marks.len(), cold, index.vectors.clone()))
            })
            .await?;
        let mut local = Local::connect(&self.options).await?;
        if previous
            .as_ref()
            .is_some_and(|bank| bank.selection == local.selection && bank.key != local.key)
        {
            return Err(Error::Conflict(
                "Yerel sunucudaki model özellikleri değişti. Arşivi yeniden aç ve seçimini doğrula.",
            ));
        }
        self.visit(false, |_, _, _, _| Ok(())).await?;
        // A stable, non-private calibration input detects a backend that
        // silently changed weights while retaining its configured alias.
        let mut probe = local
            .embed(&["Melissa".to_owned(), self.options.query(&query)])
            .await?;
        let q = probe.pop().ok_or(INVALID)?;
        let anchor = probe.pop().ok_or(INVALID)?;
        let (bank, reused) = if let Some(bank) = previous.filter(|v| v.key == local.key) {
            if bank.rows.len() != count || bank.anchor.cosine(&anchor)? < 0.999 {
                return Err(Error::Conflict(
                    "Aynı isimli model değişti. Arşivi kapatıp modeli yeniden doğrula.",
                ));
            }
            (bank, true)
        } else {
            let mut rows = Vec::with_capacity(count);
            while rows.len() < count {
                let start = rows.len();
                let inputs = self
                    .visit(false, move |archive, cat, index, _| {
                        let mut batch = Zeroizing::new(Vec::new());
                        let mut current = None;
                        let marks = index.marks.get(start..).ok_or(STALE)?;
                        for mark in marks.iter().take(BATCH) {
                            if current
                                .as_ref()
                                .is_none_or(|(source, _)| *source != mark.source)
                            {
                                let src = cat.sources.get(mark.source as usize).ok_or(STALE)?;
                                current = Some((mark.source, archive.read(src)?));
                            }
                            let (_, text) = current.as_ref().ok_or(Error::Store)?;
                            let from = mark.begin as usize;
                            let raw = text
                                .get(from..from + usize::from(mark.len))
                                .ok_or(Error::Store)?;
                            batch.push(raw.trim().to_owned());
                        }
                        Ok(batch)
                    })
                    .await?;
                rows.extend(local.embed(&inputs).await?);
            }
            (
                Arc::new(Bank {
                    key: local.key,
                    selection: local.selection,
                    anchor,
                    rows,
                }),
                false,
            )
        };
        let semantic = bank.rank(&q, self.options.min_similarity_milli)?;
        let model = self.options.model.clone();
        let min = self.options.min_similarity_milli;
        let format = self.options.format;
        let calls = local.calls;
        let tokens = local.tokens;
        let dim = local.dim;
        self.visit(false, move |archive, cat, index, _| {
            let hits = index.search(archive, cat, &terms, &semantic)?;
            index.vectors = Some(bank);
            Ok(json!({"project":archive.project,"revision":cat.revision,"hits":hits,
                "cold":cold,"passages":count,"model_calls":calls,"loopback_requests":calls+1,
                "embedding":{"model":model,"format":format,"dimension":dim,"min_similarity_milli":min,
                  "cached":reused,"input_tokens":tokens,"vector_bytes":count*dim,"sources":cat.sources.len()}}))
        }).await
    }
}

pub(in crate::library) async fn search(
    home: PathBuf,
    root: PathBuf,
    cache: Arc<Mutex<Cache>>,
    project: String,
    revision: u64,
    query: String,
    options: Options,
) -> Result<Value> {
    let job = Arc::new(Job {
        home,
        root,
        cache,
        project,
        revision,
        options,
        ticket: Arc::new(()),
    });
    tokio::time::timeout(Duration::from_secs(120), job.run(query))
        .await
        .map_err(|_| UNAVAILABLE)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_shape_zero_nonfinite_and_threshold_are_checked() {
        assert!(Vector::encode(&[0.; 8], 8).is_err());
        assert!(Vector::encode(&[f32::NAN; 8], 8).is_err());
        assert!(Vector::encode(&[f32::INFINITY; 8], 8).is_err());
        assert!(Vector::encode(&[1.; MAX_DIM + 1], MAX_DIM + 1).is_err());
        assert!(Vector::encode(&[1.; 8], 9).is_err());
        let x = Vector::encode(&[1.; 8], 8).unwrap();
        assert!(x.cosine(&Vector::encode(&[1.; 9], 9).unwrap()).is_err());
        let bank = Bank {
            key: String::new(),
            selection: String::new(),
            anchor: Vector::encode(&[1.; 8], 8).unwrap(),
            rows: vec![
                Vector::encode(&[-1.; 8], 8).unwrap(),
                Vector::encode(&[1.; 8], 8).unwrap(),
            ],
        };
        assert_eq!(bank.rank(&x, 990).unwrap(), vec![(2, 1000)]);
    }

    #[test]
    fn angular_error_is_bounded_without_one_float_buffer_per_row() {
        let mut seed = 988172u32;
        let mut samples = || {
            (0..1024)
                .map(|_| {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    seed as f32 / (u32::MAX as f32) - 0.5
                })
                .collect::<Vec<_>>()
        };
        let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
        for _ in 0..64 {
            let a = samples();
            let b = samples();
            let expected = dot(&a, &b) / (dot(&a, &a) * dot(&b, &b)).sqrt();
            let left = Vector::encode(&a, 1024).unwrap();
            assert_eq!(left.data.len(), 1024);
            let compact = left.cosine(&Vector::encode(&b, 1024).unwrap()).unwrap();
            assert!((compact - expected).abs() < 0.002);
        }
    }
}
