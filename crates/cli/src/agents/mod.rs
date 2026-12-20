//! Personal agents are small encrypted records. No per-agent thread or model.
//! Only local reads can be scheduled. Each inference is a separate manual action.
mod local;
#[cfg(test)]
mod tests;

use crate::{
    Error, Result,
    app::{App, absolute, bytes, decode, nonce, now, safe_path},
    console::settings::atomic,
    gui::search::{query_terms, search_once},
    project_memory::namespace,
};
use local::Binding;
use melissa_repository::{Limits, Repository};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

const MAX_BOOK: usize = 2 * 1024 * 1024;
const MAX_AGENTS: usize = 24;
const MAX_JOBS: usize = 48;
const MAX_DELAY: u64 = 7 * 86400;
const BUSY: Error = Error::Conflict("Bu projede başka bir ajan çalışıyor.");
const STALE: Error = Error::Conflict("Proje veya kayıt değişti. Ajan listesini yenile.");
const NO_AGENT: Error = Error::Denied("Ajan bulunamadı veya süresi doldu.");

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Agent {
    id: String,
    name: String,
    created_ms: u64,
    expires_ms: Option<u64>,
    search: bool,
    model: Option<Binding>,
    output_tokens: u32,
    remaining: u32,
    note: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Status {
    Waiting,
    Running,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
    Expired,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Job {
    id: String,
    owner: String,
    from: Option<String>,
    query: String,
    question: Option<String>,
    due_ms: u64,
    created_ms: u64,
    status: Status,
    finished_ms: Option<u64>,
    result: Option<Value>,
    error: Option<String>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Book {
    revision: u64,
    agents: Vec<Agent>,
    jobs: Vec<Job>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Request {
    List {},
    Change {
        project: String,
        revision: u64,
        operation: Operation,
    },
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Operation {
    Create {
        name: String,
        lifetime_minutes: Option<u64>,
        search: bool,
        model_id: Option<String>,
        output_tokens: u32,
        runs: u32,
    },
    Note {
        agent: String,
        note: String,
    },
    Remove {
        agent: String,
    },
    Run {
        agent: String,
        query: String,
        question: Option<String>,
        delay_seconds: u64,
    },
    Handoff {
        job: String,
        target: String,
    },
    Cancel {
        job: String,
    },
    Forget {
        job: String,
    },
    RunDue {},
}

pub(crate) fn parse(raw: &[u8]) -> Result<Request> {
    if raw.len() > 16384 {
        return Err(Error::Usage("Ajan isteği çok uzun."));
    }
    decode(raw).map_err(|_| Error::Usage("Ajan isteğinin alanları geçersiz."))
}

struct Project<'a> {
    app: &'a App,
    root: PathBuf,
    id: String,
    directory: PathBuf,
}

fn repository(app: &App, root: &Path) -> Result<Repository> {
    let repo = Repository::open(
        root,
        Limits {
            max_total_bytes: 32 * 1024 * 1024,
            max_files: 20_000,
            ..Limits::default()
        },
        vec![],
    )?;
    app.require_separate_workspace(&repo)?;
    Ok(repo)
}

impl<'a> Project<'a> {
    fn open(app: &'a App, path: &Path) -> Result<Self> {
        let root = absolute(path)?;
        let repo = repository(app, &root)?;
        let id = namespace(&repo).project;
        let directory = app
            .home
            .join("projects")
            .join(id.strip_prefix("blake3:").ok_or(Error::Store)?)
            .join("agents");
        safe_path(&directory)?;
        Ok(Self {
            app,
            root,
            id,
            directory,
        })
    }
    fn lock(&self, name: &str) -> Result<fs::File> {
        let path = self.directory.join(name);
        safe_path(&path)?;
        fs::create_dir_all(&self.directory)?;
        let file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)?;
        file.try_lock().map_err(|_| BUSY)?;
        Ok(file)
    }
    fn aad(&self) -> String {
        format!("melissa.personal-agents/v1:{}", self.id)
    }
    fn load(&self) -> Result<Book> {
        let path = self.directory.join("book.enc");
        safe_path(&path)?;
        if !path.try_exists()? {
            return Ok(Book::default());
        }
        let file = fs::File::open(path)?;
        if !file.metadata()?.is_file() {
            return Err(Error::Store);
        }
        let mut raw = Vec::new();
        file.take(MAX_BOOK as u64 + 1024).read_to_end(&mut raw)?;
        let plain = Zeroizing::new(self.app.key.open(&raw, self.aad().as_bytes())?);
        decode(&plain)
    }
    fn save(&self, book: &mut Book) -> Result {
        book.revision = book.revision.checked_add(1).ok_or(Error::Store)?;
        let raw = Zeroizing::new(bytes(book)?);
        if raw.len() > MAX_BOOK {
            return Err(Error::Usage("Ajan kaydı doldu. Eski sonuçları temizle."));
        }
        atomic(
            self.app,
            &self.directory.join("book.enc"),
            &raw,
            self.aad().as_bytes(),
        )?;
        #[cfg(unix)]
        fs::File::open(&self.directory)?.sync_all()?;
        Ok(())
    }
    fn view(&self, book: &Book) -> Result<Value> {
        let selected = local::selected(self.app).ok();
        Ok(
            json!({"workspace":self.root,"project":self.id,"revision":book.revision,"agents":book.agents,"jobs":book.jobs,
            "local_model":selected,"now_ms":now()?,"max_agents":MAX_AGENTS,"max_jobs":MAX_JOBS}),
        )
    }
    // Lost ownership after a crash is never permission to repeat a model call.
    fn recover(&self, book: &mut Book, time: u64) -> Result {
        let mut dirty = book.expire(time);
        if book.jobs.iter().any(|j| j.status == Status::Running) {
            match self.lock("execute.lock") {
                Ok(_lock) => {
                    for job in book.jobs.iter_mut().filter(|j| j.status == Status::Running) {
                        job.finish(Status::Interrupted, time);
                        dirty = true;
                    }
                }
                Err(Error::Conflict(_)) => (),
                Err(e) => return Err(e),
            }
        }
        if dirty {
            self.save(book)?;
        }
        Ok(())
    }
}

impl Agent {
    fn valid(&self, time: u64) -> bool {
        self.created_ms <= time && self.expires_ms.is_none_or(|end| time < end)
    }
}
impl Job {
    fn finish(&mut self, status: Status, time: u64) {
        self.status = status;
        self.finished_ms = Some(time);
    }
}
impl Book {
    fn expire(&mut self, time: u64) -> bool {
        let n = self.agents.len();
        self.agents
            .retain(|a| a.expires_ms.is_none_or(|end| time < end));
        // An expired agent leaves a minimal receipt, no prompt, notes or answer.
        for job in &mut self.jobs {
            if job.status != Status::Expired && !self.agents.iter().any(|a| a.id == job.owner) {
                job.query.clear();
                job.question = None;
                job.result = None;
                job.error = None;
                job.from = None;
                job.finish(Status::Expired, time);
            }
        }
        self.agents.len() != n
    }
    fn agent(&self, id: &str, time: u64) -> Result<&Agent> {
        self.agents
            .iter()
            .find(|a| a.id == id && a.valid(time))
            .ok_or(NO_AGENT)
    }
    fn capacity(&self, id: &str, due: u64) -> Result<&Agent> {
        let agent = self.agent(id, due)?;
        let reserved = self
            .jobs
            .iter()
            .filter(|j| j.owner == id && j.status == Status::Waiting)
            .count();
        if reserved >= agent.remaining as usize {
            return Err(Error::Denied("Ajanın kullanılabilir görev hakkı kalmadı."));
        }
        Ok(agent)
    }
    fn waiting(&mut self, id: &str) -> Result<&mut Job> {
        self.jobs
            .iter_mut()
            .find(|j| j.id == id && j.status == Status::Waiting)
            .ok_or(Error::Conflict("Yalnız bekleyen bir iş değiştirilebilir."))
    }
    fn due(&self, time: u64) -> Option<String> {
        self.jobs
            .iter()
            .filter(|j| j.status == Status::Waiting && j.due_ms <= time && j.question.is_none())
            .min_by_key(|j| j.due_ms)
            .map(|j| j.id.clone())
    }
}
fn validate_text(text: &str, limit: usize) -> Result {
    if text.trim().is_empty()
        || text.len() > limit
        || text.chars().any(|c| c.is_control() && c != '\n')
    {
        return Err(Error::Usage("Boş, çok uzun veya geçersiz metin."));
    }
    Ok(())
}

impl Book {
    // Returning a job ID requests an immediate claim under the same lock.
    fn edit(&mut self, app: &App, op: Operation, time: u64) -> Result<Option<String>> {
        match op {
            Operation::Create {
                name,
                lifetime_minutes,
                search,
                model_id,
                output_tokens,
                runs,
            } => {
                let name = name.trim();
                validate_text(name, 80)?;
                if name.contains('\n')
                    || self.agents.len() >= MAX_AGENTS
                    || self.agents.iter().any(|a| a.name == name)
                {
                    return Err(Error::Usage(
                        "Benzersiz, tek satırlık bir ad gir. Üst sınır 24 ajan.",
                    ));
                }
                if !(1..=1000).contains(&runs)
                    || lifetime_minutes.is_some_and(|m| !(1..=1440).contains(&m))
                {
                    return Err(Error::Usage("1–1000 iş ve 1–1440 dakika seç."));
                }
                let model = match model_id {
                    Some(id) => {
                        let selected = local::selected(app)?;
                        if id != selected.id {
                            return Err(STALE);
                        }
                        if !(1..=2048).contains(&output_tokens)
                            || output_tokens > selected.max_tokens
                        {
                            return Err(Error::Denied(
                                "Yanıt sınırı modelin veya ajanın bütçesini aşıyor.",
                            ));
                        }
                        Some(selected)
                    }
                    None if search && output_tokens == 0 => None,
                    None => return Err(Error::Denied("Yerel arama veya bir yerel model seç.")),
                };
                self.agents.push(Agent {
                    id: nonce()?,
                    name: name.to_owned(),
                    created_ms: time,
                    expires_ms: lifetime_minutes.map(|m| time + m * 60000),
                    search,
                    model,
                    output_tokens,
                    remaining: runs,
                    note: String::new(),
                });
            }
            Operation::Note { agent, note } => {
                let a = self
                    .agents
                    .iter_mut()
                    .find(|a| a.id == agent && a.valid(time))
                    .ok_or(NO_AGENT)?;
                if a.model.is_none() {
                    return Err(Error::Denied(
                        "Özel not yalnız model kullanan ajanlar içindir.",
                    ));
                }
                if !note.is_empty() {
                    validate_text(&note, 1024)?;
                }
                a.note = note;
            }
            Operation::Remove { agent } => {
                self.agent(&agent, time)?;
                if self
                    .jobs
                    .iter()
                    .any(|j| j.owner == agent && j.status == Status::Running)
                {
                    return Err(BUSY);
                }
                self.jobs.retain(|j| j.owner != agent);
                for j in &mut self.jobs {
                    if j.from.as_ref() == Some(&agent) {
                        j.from = None;
                    }
                }
                self.agents.retain(|a| a.id != agent);
            }
            Operation::Run {
                agent,
                query,
                question,
                delay_seconds,
            } => {
                if self.jobs.len() >= MAX_JOBS {
                    return Err(Error::Usage(
                        "En fazla 48 iş saklanır. Önce eski bir sonucu sil.",
                    ));
                }
                if delay_seconds > MAX_DELAY {
                    return Err(Error::Usage("En fazla yedi gün ertele."));
                }
                let due_ms = time + delay_seconds * 1000;
                self.agent(&agent, time)?;
                let a = self.capacity(&agent, due_ms)?;
                if question.is_none() || !query.is_empty() {
                    if !a.search {
                        return Err(Error::Denied("Bu ajanın proje arama izni yok."));
                    }
                    query_terms(&query)?;
                }
                if let Some(text) = &question {
                    validate_text(text, 2048)?;
                    if delay_seconds != 0 {
                        return Err(Error::Denied("Zamanlanmış işler modele erişemez."));
                    }
                    let binding = a.model.as_ref().ok_or(Error::Denied("Model izni yok."))?;
                    if *binding != local::selected(app)? {
                        return Err(STALE);
                    }
                }
                let id = nonce()?;
                self.jobs.push(Job {
                    id: id.clone(),
                    owner: agent,
                    from: None,
                    query,
                    question,
                    due_ms,
                    created_ms: time,
                    status: Status::Waiting,
                    finished_ms: None,
                    result: None,
                    error: None,
                });
                return Ok((delay_seconds == 0).then_some(id));
            }
            Operation::Handoff { job, target } => {
                let waiting = self.waiting(&job)?;
                if waiting.owner == target
                    || waiting.from.is_some()
                    || waiting.question.is_some()
                    || waiting.due_ms <= time
                {
                    return Err(Error::Denied(
                        "Yalnız gelecekteki bir arama bir kez devredilebilir.",
                    ));
                }
                let due = waiting.due_ms;
                self.agent(&target, time)?;
                if !self.capacity(&target, due)?.search {
                    return Err(Error::Denied("Hedef ajanın arama izni yok."));
                }
                let waiting = self.waiting(&job)?;
                waiting.from = Some(std::mem::replace(&mut waiting.owner, target));
            }
            Operation::Cancel { job } => {
                self.waiting(&job)?.finish(Status::Cancelled, time);
            }
            Operation::Forget { job } => {
                let index = self
                    .jobs
                    .iter()
                    .position(|j| j.id == job && j.finished_ms.is_some())
                    .ok_or(Error::Denied("Yalnız kapanmış kayıt silinebilir."))?;
                self.jobs.remove(index);
            }
            Operation::RunDue {} => return Ok(self.due(time)),
        }
        Ok(None)
    }
    fn claim(&mut self, id: &str, time: u64) -> Result<(Agent, Job)> {
        let job = self.waiting(id)?;
        if job.due_ms > time || job.created_ms > time {
            return Err(STALE);
        }
        job.status = Status::Running;
        let job = job.clone();
        let agent = self
            .agents
            .iter_mut()
            .find(|a| a.id == job.owner && a.valid(time))
            .ok_or(NO_AGENT)?;
        agent.remaining = agent
            .remaining
            .checked_sub(1)
            .ok_or(Error::Denied("İş bütçesi tükendi."))?;
        Ok((agent.clone(), job))
    }
}

async fn execute(project: &Project<'_>, agent: &Agent, job: &Job) -> Result<Value> {
    let mut report = json!({"model_calls":0,"hits":[]});
    if !job.query.is_empty() {
        if !agent.search {
            return Err(Error::Denied("Arama izni gerekli."));
        }
        let query = job.query.clone();
        let repo = repository(project.app, &project.root)?;
        if namespace(&repo).project != project.id {
            return Err(STALE);
        }
        report = tokio::task::spawn_blocking(move || search_once(&repo, &query))
            .await
            .map_err(|_| Error::Repository)??;
    }
    if let Some(question) = job.question.as_ref() {
        if !agent.valid(now()?) || Project::open(project.app, &project.root)?.id != project.id {
            return Err(STALE);
        }
        let answer = local::ask(project.app, agent, question, &report["hits"]).await?;
        report["model_calls"] = json!(1);
        report["answer"] = answer;
    }
    Ok(report)
}

pub(crate) async fn handle(app: &App, root: &Path, request: Request) -> Result<Value> {
    let project = Project::open(app, root)?;
    let lock = project.lock("book.lock")?;
    let mut book = project.load()?;
    let time = now()?;
    project.recover(&mut book, time)?;
    let Request::Change {
        project: expected,
        revision,
        operation,
    } = request
    else {
        return project.view(&book);
    };
    if project.id != expected || revision != book.revision {
        return Err(STALE);
    }
    let due = matches!(operation, Operation::RunDue {});
    let Some(id) = book.edit(app, operation, time)? else {
        if !due {
            project.save(&mut book)?;
        }
        return project.view(&book);
    };
    let _execution = project.lock("execute.lock")?;
    let (agent, job) = book.claim(&id, time)?;
    project.save(&mut book)?;
    drop(lock);
    drop(book);
    let outcome = execute(&project, &agent, &job).await;
    // A busy reader may briefly hold the book. Never re-run a completed call.
    let mut retries = 0;
    let _lock = loop {
        match project.lock("book.lock") {
            Ok(file) => break file,
            Err(Error::Conflict(_)) if retries < 100 => {
                retries += 1;
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            Err(e) => return Err(e),
        }
    };
    let time = now()?;
    let mut book = project.load()?;
    book.expire(time);
    let current = book.jobs.iter_mut().find(|j| j.id == id).ok_or(STALE)?;
    if current.status == Status::Running {
        if !agent.valid(time) || Project::open(app, root)?.id != project.id {
            return Err(STALE);
        }
        match outcome {
            Ok(value) => {
                current.finish(Status::Completed, time);
                current.result = Some(value);
            }
            Err(e) => {
                current.finish(Status::Failed, time);
                current.error = Some(e.to_string());
            }
        }
    }
    project.save(&mut book)?;
    project.view(&book)
}

/// One sleep deadline for the entire open project. Periodic reconciliation
/// also picks up edits from a separate CLI without a worker per agent.
pub(crate) async fn tick(home: &Path, root: &Path) -> Result<(u64, bool)> {
    let idle = (60_000, false);
    if !home.join("projects").try_exists()? {
        return Ok(idle);
    }
    let app = App::open(home)?;
    let project = Project::open(&app, root)?;
    if !project.directory.join("book.enc").try_exists()? {
        return Ok(idle);
    }
    let lock = project.lock("book.lock")?;
    let mut book = project.load()?;
    let time = now()?;
    let old = book.revision;
    project.recover(&mut book, time)?;
    if book.due(time).is_some() {
        let req = Request::Change {
            project: project.id,
            revision: book.revision,
            operation: Operation::RunDue {},
        };
        drop(lock);
        drop(book);
        handle(&app, root, req).await?;
        return Ok((100, true));
    }
    let deadline = book
        .jobs
        .iter()
        .filter(|j| j.status == Status::Waiting)
        .map(|j| j.due_ms)
        .chain(book.agents.iter().filter_map(|a| a.expires_ms))
        .min();
    Ok((
        deadline
            .map(|d| d.saturating_sub(time).clamp(10, 60000))
            .unwrap_or(60000),
        old != book.revision,
    ))
}
