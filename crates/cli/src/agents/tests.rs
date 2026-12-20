use super::*;

struct Fixture {
    _root: tempfile::TempDir,
    app: App,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let home = base.join("state");
        let root = base.join("project");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("Takvim.rs"), "// Ocak\n// ARALIK ayı\n").unwrap();
        fs::write(root.join(".env"), "ARALIK=gizli").unwrap();
        App::init(&home).unwrap();
        let app = App::open(&home).unwrap();
        Self {
            _root: tmp,
            app,
            root,
        }
    }
    async fn view(&self) -> Value {
        handle(&self.app, &self.root, Request::List {})
            .await
            .unwrap()
    }
    async fn edit(&self, v: &Value, op: Value) -> Result<Value> {
        let raw = bytes(
            &json!({"action":"change","project":v["project"],"revision":v["revision"],"operation":op}),
        )?;
        handle(&self.app, &self.root, parse(&raw)?).await
    }
    async fn add(&self, name: &str) -> Value {
        self.edit(
            &self.view().await,
            json!({"kind":"create","name":name,"search":true,"runs":1,"output_tokens":0}),
        )
        .await
        .unwrap()
    }
    fn model(&self, endpoint: &str, name: &str) {
        let mut v: Value = serde_json::from_str(include_str!(
            "../../../../examples/cli/settings.template.json"
        ))
        .unwrap();
        v["protocol"] = json!("open_ai_chat_completions");
        v["credential"] = json!({"kind":"none"});
        v["endpoint"] = json!(endpoint);
        v["context_tokens"] = json!(4096);
        v["max_output_tokens"] = json!(256);
        v["model"] = json!(name);
        v["rate_card"]["source"] = json!({"kind":"operator_declared","note":"offline test"});
        self.app
            .save_settings(&serde_json::from_value(v).unwrap())
            .unwrap();
    }
    fn consent(&self, allow: bool) {
        let mut prefs = crate::console::settings::read(&self.app).unwrap();
        prefs.api_consent = allow;
        crate::console::settings::write(&self.app, &prefs).unwrap();
    }
}
fn search(agent: &Value, delay: u64) -> Value {
    json!({"kind":"run","agent":agent,"query":"Aralık","delay_seconds":delay})
}

#[tokio::test]
async fn real_hits_persist_across_reopen_with_a_single_budget_debit() {
    let f = Fixture::new();
    let v = f.add("Takvim incelemesi").await;
    let operation = search(&v["agents"][0]["id"], 0);
    let answer = f.edit(&v, operation.clone()).await.unwrap();
    assert_eq!(answer["jobs"][0]["status"], "completed");
    assert_eq!(
        answer["jobs"][0]["result"]["hits"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(answer["jobs"][0]["result"]["hits"][0]["line"], 2);
    assert_eq!(answer["jobs"][0]["result"]["model_calls"], 0);
    assert_eq!(answer["agents"][0]["remaining"], 0);
    assert!(matches!(
        f.edit(&v, operation.clone()).await,
        Err(Error::Conflict(_))
    ));
    assert!(matches!(
        f.edit(&answer, operation).await,
        Err(Error::Denied(_))
    ));
    let app = App::open(&f.app.home).unwrap();
    let fresh = handle(&app, &f.root, Request::List {}).await.unwrap();
    assert_eq!(fresh["jobs"], answer["jobs"]);
    let file = Project::open(&app, &f.root)
        .unwrap()
        .directory
        .join("book.enc");
    let mut raw = fs::read(&file).unwrap();
    assert!(!String::from_utf8_lossy(&raw).contains("Takvim"));
    let n = raw.len();
    raw[n - 1] ^= 1;
    fs::write(&file, raw).unwrap();
    assert!(handle(&app, &f.root, Request::List {}).await.is_err());
}

#[tokio::test]
async fn project_and_identity_changes_reject_stale_actions_and_swapped_ciphertext() {
    let f = Fixture::new();
    let v = f.add("Proje A").await;
    let first = Project::open(&f.app, &f.root).unwrap();
    fs::rename(&f.root, f.root.with_extension("old")).unwrap();
    fs::create_dir(&f.root).unwrap();
    let other = Project::open(&f.app, &f.root).unwrap();
    assert_ne!(first.id, other.id);
    assert_eq!(f.view().await["agents"], json!([]));
    assert!(f.edit(&v, search(&v["agents"][0]["id"], 0)).await.is_err());
    fs::copy(
        first.directory.join("book.enc"),
        other.directory.join("book.enc"),
    )
    .unwrap();
    assert!(other.load().is_err());
    assert!(Project::open(&f.app, &f.app.home).is_err());
}

#[tokio::test]
async fn handoff_is_explicit_once_only_and_releases_reservation_on_cancel() {
    let f = Fixture::new();
    f.add("A").await;
    let v = f.add("B").await;
    let a = &v["agents"][0]["id"];
    let b = &v["agents"][1]["id"];
    let waiting = f.edit(&v, search(a, 300)).await.unwrap();
    assert!(f.edit(&waiting, search(a, 0)).await.is_err());
    let id = &waiting["jobs"][0]["id"];
    let moved = f
        .edit(&waiting, json!({"kind":"handoff","job":id,"target":b}))
        .await
        .unwrap();
    assert_eq!(&moved["jobs"][0]["owner"], b);
    assert_eq!(&moved["jobs"][0]["from"], a);
    assert!(
        f.edit(&moved, json!({"kind":"handoff","job":id,"target":a}))
            .await
            .is_err()
    );
    let cancelled = f
        .edit(&moved, json!({"kind":"cancel","job":id}))
        .await
        .unwrap();
    assert_eq!(cancelled["jobs"][0]["status"], "cancelled");
    let v = f.edit(&cancelled, search(b, 0)).await.unwrap();
    assert_eq!(v["agents"][1]["remaining"], 0);
    assert_eq!(v["agents"][0]["remaining"], 1);
    let v = f
        .edit(&v, json!({"kind":"remove","agent":b}))
        .await
        .unwrap();
    assert_eq!(v["jobs"], json!([]));
    assert_eq!(v["agents"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn expiry_purges_sensitive_fields_and_cannot_be_reactivated() {
    let f = Fixture::new();
    let v=f.edit(&f.view().await,json!({"kind":"create","name":"Tek saat","search":true,"runs":2,"lifetime_minutes":1,"output_tokens":0})).await.unwrap();
    let id = &v["agents"][0]["id"];
    assert!(f.edit(&v, search(id, 61)).await.is_err());
    let v = f.edit(&v, search(id, 0)).await.unwrap();
    let v = f.edit(&v, search(id, 20)).await.unwrap();
    let project = Project::open(&f.app, &f.root).unwrap();
    let mut book = project.load().unwrap();
    let end = v["agents"][0]["expires_ms"].as_u64().unwrap();
    project.recover(&mut book, end).unwrap();
    let fresh = f.view().await;
    assert_eq!(fresh["agents"], json!([]));
    for job in fresh["jobs"].as_array().unwrap() {
        assert_eq!(job["status"], "expired");
        assert_eq!(job["query"], "");
        assert!(job["result"].is_null());
    }
    assert!(f.edit(&fresh, search(id, 0)).await.is_err());
}

#[tokio::test]
async fn lost_execution_lease_records_interruption_and_no_replay() {
    let f = Fixture::new();
    let v = f.add("Tek iş").await;
    let project = Project::open(&f.app, &f.root).unwrap();
    let hold = project.lock("execute.lock").unwrap();
    assert!(f.edit(&v, search(&v["agents"][0]["id"], 0)).await.is_err());
    let mut book = project.load().unwrap();
    let op = serde_json::from_value(search(&v["agents"][0]["id"], 0)).unwrap();
    let id = book.edit(&f.app, op, now().unwrap()).unwrap().unwrap();
    book.claim(&id, now().unwrap()).unwrap();
    project.save(&mut book).unwrap();
    assert_eq!(f.view().await["jobs"][0]["status"], "running");
    drop(hold);
    let v = f.view().await;
    assert_eq!(v["jobs"][0]["status"], "interrupted");
    assert_eq!(v["agents"][0]["remaining"], 0);
    assert!(project.load().unwrap().due(u64::MAX).is_none());
}

#[tokio::test]
async fn due_search_runs_once_after_restart() {
    let f = Fixture::new();
    let v = f.add("Zaman").await;
    let waiting = f.edit(&v, search(&v["agents"][0]["id"], 30)).await.unwrap();
    let p = Project::open(&f.app, &f.root).unwrap();
    assert!(!tick(&f.app.home, &f.root).await.unwrap().1);
    let mut book = p.load().unwrap();
    book.jobs[0].due_ms = now().unwrap();
    p.save(&mut book).unwrap();
    let (left, right) = tokio::join!(tick(&f.app.home, &f.root), tick(&f.app.home, &f.root));
    assert!(left.is_ok() || right.is_ok());
    assert!(!tick(&f.app.home, &f.root).await.unwrap().1);
    let answer = f.view().await;
    assert_eq!(answer["jobs"].as_array().unwrap().len(), 1);
    assert_eq!(answer["jobs"][0]["id"], waiting["jobs"][0]["id"]);
    assert_eq!(answer["jobs"][0]["status"], "completed");
    assert_eq!(answer["agents"][0]["remaining"], 0);
}

#[tokio::test]
async fn model_is_pinned_and_consent_scope_and_time_are_rechecked() {
    let f = Fixture::new();
    let url = "http://127.0.0.1:1/v1/chat/completions";
    f.model(url, "original");
    assert!(f.view().await["local_model"].is_null());
    f.consent(true);
    let v = f.view().await;
    let key = &v["local_model"]["id"];
    assert!(key.is_string());
    let create = json!({"kind":"create","name":"Özel","search":false,"runs":3,"model_id":key,"output_tokens":32});
    let v = f.edit(&v, create).await.unwrap();
    let id = &v["agents"][0]["id"];
    assert!(f.edit(&v, search(id, 0)).await.is_err());
    let mut ask =
        json!({"kind":"run","agent":id,"query":"","question":"Merhaba","delay_seconds":10});
    assert!(f.edit(&v, ask.clone()).await.is_err());
    ask["delay_seconds"] = json!(0);
    f.model(url, "other");
    assert!(f.edit(&v, ask.clone()).await.is_err());
    f.model(url, "original");
    f.consent(false);
    assert!(f.edit(&v, ask.clone()).await.is_err());
    assert_eq!(f.view().await["agents"][0]["remaining"], 3);
    f.consent(true);
    let v = f.edit(&v, ask).await.unwrap();
    assert_eq!(v["jobs"][0]["status"], "failed");
    assert_eq!(v["agents"][0]["remaining"], 2);
    let mut cfg = f.app.settings().unwrap();
    cfg.rate_card.input_micro_usd_per_million = 1;
    f.app.save_settings(&cfg).unwrap();
    assert!(f.view().await["local_model"].is_null());
}

#[test]
fn reject_unknown_fields_duplicate_keys_and_oversize_requests() {
    for raw in [
        r#"{"action":"list","extra":true}"#,
        r#"{"action":"list","action":"list"}"#,
        r#"{"action":"change","revision":1,"project":"x","operation":{"kind":"run_due","command":"x"}}"#,
    ] {
        assert!(parse(raw.as_bytes()).is_err(), "{raw}");
    }
    assert!(parse(&vec![0; 16385]).is_err());
}

#[test]
fn streamed_results_match_interactive_order_and_detect_changes() {
    let f = Fixture::new();
    for n in 0..20 {
        fs::write(
            f.root.join(format!("yıl-{n}.md")),
            format!("Aralık {n}\nARALIK\n"),
        )
        .unwrap();
    }
    fs::write(f.root.join("aralık.bin"), b"a\0b").unwrap();
    let repo = repository(&f.app, &f.root).unwrap();
    let result = search_once(&repo, "aralık").unwrap();
    assert_eq!(result["hits"].as_array().unwrap().len(), 5);
    assert_eq!(result["more"], true);
    assert_eq!(result["hits"][0]["excerpt"], "ARALIK");
    assert_eq!(result["hits"][0]["line"], 2);
    assert_eq!(result["hits"][0]["path"], "yıl-0.md");
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let r = repo.fold_snapshot(&cancel, (), |_, path, _| {
        if path == "Takvim.rs" {
            fs::write(f.root.join("additional.txt"), "changed").unwrap();
        }
    });
    assert!(r.is_err());
}

#[cfg(unix)]
#[tokio::test]
async fn symlinks_in_agent_storage_are_refused() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let p = Project::open(&f.app, &f.root).unwrap();
    fs::create_dir_all(&p.directory).unwrap();
    let target = f.root.join("Takvim.rs");
    let original = fs::read(&target).unwrap();
    symlink(&target, p.directory.join("book.enc")).unwrap();
    assert!(handle(&f.app, &f.root, Request::List {}).await.is_err());
    assert_eq!(fs::read(target).unwrap(), original);
}

#[tokio::test]
async fn deleting_the_sender_cannot_renew_the_handoff_allowance() {
    let f = Fixture::new();
    f.add("A").await;
    f.add("B").await;
    let v = f.add("C").await;
    let a = &v["agents"][0]["id"];
    let b = &v["agents"][1]["id"];
    let c = &v["agents"][2]["id"];
    let queued = f.edit(&v, search(a, 300)).await.unwrap();
    let id = &queued["jobs"][0]["id"];
    let moved = f
        .edit(&queued, json!({"kind":"handoff","job":id,"target":b}))
        .await
        .unwrap();
    let removed = f
        .edit(&moved, json!({"kind":"remove","agent":a}))
        .await
        .unwrap();
    assert_eq!(&removed["jobs"][0]["owner"], b);
    assert!(matches!(
        f.edit(&removed, json!({"kind":"handoff","job":id,"target":c}))
            .await,
        Err(Error::Denied(_))
    ));
}
