use super::*;
use crate::{
    app::put,
    console::{
        chat::{Conversation, Proposal},
        execution::create_task,
    },
    project::{Command, tests::Fixture},
};
use melissa_core_contracts::{CompletionEvidence, TaskState};
use serde_json::{Value, json};

fn create(f: &Fixture, paths: &[&str]) -> Value {
    let mut c = Conversation::new(&f.source, &f.app.settings().unwrap()).unwrap();
    let snapshot = Repository::open(&f.source, Default::default(), vec![])
        .unwrap()
        .snapshot(&AtomicBool::new(false))
        .unwrap();
    c.proposal = Some(Proposal {
        goal: "implement the requested feature in main.py".into(),
        paths: paths.iter().map(|p| (*p).into()).collect(),
        summary: "Change the approved files.".into(),
        source_digest: snapshot.digest,
        checks: BTreeMap::from([(
            "test".into(),
            Command {
                executable: "python".into(),
                argv: vec!["-m".into(), "unittest".into()],
                cwd: ".".into(),
            },
        )]),
    });
    let result = create_task(&f.app, &c).unwrap();
    assert_eq!(result["separate_copy"], true);
    assert_eq!(result["project_origin"], json!(f.source));
    result
}

// Inject only the host-delivery boundary. Real local store transitions,
// snapshot reads, permission checks, broker writes and undo run below.
fn delivered(f: &Fixture, paths: &[&str], edit: impl FnOnce(&Path)) -> (String, PathBuf) {
    let value = create(f, paths);
    let root = PathBuf::from(value["workspace"].as_str().unwrap());
    let id = value["task_id"].as_str().unwrap().to_owned();
    assert!(f.app.stage_preview(&id, "apply").is_err());
    let (_, mut s) = f.running_value(value);
    edit(&root);
    let snap = Repository::open(&root, Default::default(), vec![])
        .unwrap()
        .snapshot(&AtomicBool::new(false))
        .unwrap();
    let proof = "cli:delivery:fixture";
    put(&mut s,&id,proof,"verified.task.delivery",&serde_json::to_vec(&json!({
        "schema_version":"melissa.cli-task-delivery/v1","task_id":id,
        "source_digest":snap.digest,"protected_checks_passed":true,"protected_checks_kind":"host_source_bound_project_checks"
    })).unwrap()).unwrap();
    let record = s.journal().task(&id).unwrap();
    let selected = s
        .set_final_artifact(&id, record.record.version, proof)
        .unwrap();
    let verifying = s
        .transition_task(&id, selected.record.version, TaskState::Verifying, None)
        .unwrap();
    let hash = s.artifact_metadata(&id, proof).unwrap().digest;
    s.transition_task(
        &id,
        verifying.record.version,
        TaskState::Completed,
        Some(&CompletionEvidence {
            task_id: id.clone(),
            acceptance_digest: record.contract.acceptance_contract_digest,
            final_digest: hash.clone(),
            verified_digest: hash,
            verifier_run_id: "fixture:stage".into(),
            protected_checks_passed: true,
            actual_tool_run: true,
            raw_artifact_refs: vec![proof.into()],
        }),
    )
    .unwrap();
    (id, root)
}
const ORIGINAL: &str = "print('source')\n";
const EDIT: &str = "print('Türkçe ✓')\n";
fn edit(copy: &Path) {
    fs::write(copy.join("main.py"), EDIT).unwrap()
}
fn content(f: &Fixture) -> String {
    fs::read_to_string(f.source.join("main.py")).unwrap()
}
#[test]
fn approval_detects_original_change_and_denies_stale_proposal() {
    let f = Fixture::new(false);
    let value = create(&f, &["main.py"]);
    let id = value["task_id"].as_str().unwrap();
    let root = Path::new(value["workspace"].as_str().unwrap());
    assert_ne!(root, f.source);
    assert_eq!(fs::read_to_string(root.join("main.py")).unwrap(), ORIGINAL);
    fs::write(f.source.join("main.py"), "my edit").unwrap();
    assert!(
        f.app
            .approve(
                id,
                value["approval"]["request_id"].as_str().unwrap(),
                value["approval"]["digest"].as_str().unwrap()
            )
            .is_err()
    );
    assert_eq!(content(&f), "my edit");
}
#[test]
fn apply_and_undo_bind_exact_bytes_and_replay_once() {
    let f = Fixture::new(false);
    let (id, copy) = delivered(&f, &["main.py"], edit);
    assert_eq!(content(&f), ORIGINAL);
    assert!(f.app.stage_preview(&id, "undo").is_err());
    let p = f.app.stage_preview(&id, "apply").unwrap();
    assert_eq!(p["changes"][0]["before"], ORIGINAL);
    assert_eq!(p["changes"][0]["after"], EDIT);
    let hash = p["review_digest"].as_str().unwrap();
    assert!(f.app.stage_commit(&id, "apply", "stale").is_err());
    assert_eq!(content(&f), ORIGINAL);
    let result = f.app.stage_commit(&id, "apply", hash).unwrap();
    assert_eq!(content(&f), EDIT);
    let reopened = App::open(&f.app.home).unwrap();
    let again = reopened.stage_commit(&id, "apply", hash).unwrap();
    assert_eq!(again["child"], result["child"]);
    assert_eq!(again["replayed"], true);
    fs::write(copy.join("main.py"), "copy edit after acceptance").unwrap();
    let undo = reopened.stage_preview(&id, "undo").unwrap();
    assert!(reopened.stage_commit(&id, "undo", hash).is_err());
    let inverse = undo["review_digest"].as_str().unwrap();
    reopened.stage_commit(&id, "undo", inverse).unwrap();
    assert_eq!(content(&f), ORIGINAL);
    assert_eq!(
        reopened.stage_commit(&id, "undo", inverse).unwrap()["replayed"],
        true
    );
    assert_eq!(reopened.stage_status(&id).unwrap()["step"], "undone");
    assert!(reopened.stage_commit(&id, "apply", hash).is_err());
}
#[test]
fn new_and_deleted_files_round_trip() {
    let f = Fixture::new(false);
    fs::write(f.source.join("old.py"), "old").unwrap();
    let (id, _) = delivered(&f, &["main.py", "old.py", "new.py"], |root| {
        edit(root);
        fs::remove_file(root.join("old.py")).unwrap();
        fs::write(root.join("new.py"), "new").unwrap();
    });
    for op in ["apply", "undo"] {
        let preview = f.app.stage_preview(&id, op).unwrap();
        assert_eq!(preview["changes"].as_array().unwrap().len(), 3);
        f.app
            .stage_commit(&id, op, preview["review_digest"].as_str().unwrap())
            .unwrap();
        assert_eq!(f.source.join("old.py").exists(), op == "undo");
        assert_eq!(f.source.join("new.py").exists(), op == "apply");
    }
    assert_eq!(fs::read_to_string(f.source.join("old.py")).unwrap(), "old");
    assert_eq!(content(&f), ORIGINAL);
}
#[test]
fn changed_original_blocks_apply_and_undo() {
    for op in ["apply", "undo"] {
        let f = Fixture::new(false);
        let (id, _) = delivered(&f, &["main.py"], edit);
        if op == "undo" {
            let p = f.app.stage_preview(&id, "apply").unwrap();
            f.app
                .stage_commit(&id, "apply", p["review_digest"].as_str().unwrap())
                .unwrap();
        }
        let p = f.app.stage_preview(&id, op).unwrap();
        fs::write(f.source.join("main.py"), "user changes").unwrap();
        assert!(
            f.app
                .stage_commit(&id, op, p["review_digest"].as_str().unwrap())
                .is_err()
        );
        assert_eq!(content(&f), "user changes");
    }
}
#[test]
fn unapproved_binary_or_tampered_copy_denied() {
    for case in ["scope", "binary", "tamper", "empty"] {
        let f = Fixture::new(false);
        let (id, copy) = delivered(&f, &["main.py"], |root| match case {
            "scope" => fs::write(root.join("rogue.py"), "not allowed").unwrap(),
            "binary" => fs::write(root.join("main.py"), [0, 255]).unwrap(),
            "tamper" => edit(root),
            _ => {}
        });
        if case == "tamper" {
            fs::write(copy.join("main.py"), "changed").unwrap()
        }
        assert!(f.app.stage_preview(&id, "apply").is_err(), "{case}");
        assert_eq!(content(&f), ORIGINAL);
    }
}
#[test]
fn interrupted_intent_never_retries() {
    let f = Fixture::new(false);
    let (id, _) = delivered(&f, &["main.py"], edit);
    let p = f.app.stage_preview(&id, "apply").unwrap();
    put(
        &mut f.app.store(&id).unwrap(),
        &id,
        "stage:apply:intent",
        "stage.intent",
        b"{}",
    )
    .unwrap();
    assert_eq!(f.app.stage_status(&id).unwrap()["step"], "reconcile");
    assert!(
        f.app
            .stage_commit(&id, "apply", p["review_digest"].as_str().unwrap())
            .is_err()
    );
    assert_eq!(content(&f), ORIGINAL);
}

async fn api(server: &crate::gui::GuiServer, endpoint: &str, body: &Value) -> Value {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let body = body.to_string();
    let port = server.port;
    let mut conn = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let request = format!(
        "POST /api/stage/{endpoint} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nX-Melissa-Token: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        server.token,
        body.len()
    );
    conn.write_all(request.as_bytes()).await.unwrap();
    let mut result = String::new();
    conn.read_to_string(&mut result).await.unwrap();
    serde_json::from_str(result.split_once("\r\n\r\n").unwrap().1).unwrap()
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn gui_and_cli_share_review_and_reject_stale_browser() {
    let f = Fixture::new(false);
    let (id, _) = delivered(&f, &["main.py"], edit);
    let mut c = Conversation::new(&f.source, &f.app.settings().unwrap()).unwrap();
    c.last_task = Some(id.clone());
    c.save(&f.app).unwrap();
    let server = crate::gui::start_server(&f.app.home, Some(&f.source), 0)
        .await
        .unwrap();
    let mut body = json!({"task_id":id,"operation":"apply","conversation_id":c.id});
    let preview = api(&server, "preview", &body).await;
    assert_eq!(preview["ok"], true, "{preview}");
    let mut arguments = vec![
        "--home".into(),
        f.app.home.clone().into_os_string(),
        "--json".into(),
        "task".into(),
        "stage-preview".into(),
        id.clone().into(),
    ];
    let cli = crate::dispatch::run(&crate::args::parse(arguments.clone()).unwrap())
        .await
        .unwrap();
    assert_eq!(preview["data"], cli);
    assert_eq!(content(&f), ORIGINAL);
    body["review_digest"] = cli["review_digest"].clone();
    body["conversation_id"] = json!("wrong");
    assert_eq!(api(&server, "commit", &body).await["ok"], false);
    body["conversation_id"] = json!(c.id);
    assert_eq!(content(&f), ORIGINAL);
    let commit = api(&server, "commit", &body).await;
    assert_eq!(commit["ok"], true, "{commit}");
    assert_eq!(content(&f), EDIT);
    assert_eq!(
        api(&server, "commit", &body).await["data"]["replayed"],
        true
    );
    body["operation"] = json!("undo");
    assert_eq!(api(&server, "commit", &body).await["ok"], false);
    let undo = api(&server, "preview", &body).await;
    arguments[4] = "stage-undo".into();
    assert!(crate::args::parse(arguments.clone()).is_err());
    arguments.push("--digest".into());
    arguments.push(undo["data"]["review_digest"].as_str().unwrap().into());
    let result = crate::dispatch::run(&crate::args::parse(arguments).unwrap())
        .await
        .unwrap();
    assert_eq!(result["operation"], "undo");
    assert_eq!(content(&f), ORIGINAL);
    server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires local Chromium, Node and Playwright"]
async fn browser_reviews_working_copy_and_reverses_original() {
    use std::process::{Command, Stdio};
    let f = Fixture::new(false);
    let (id, _) = delivered(&f, &["main.py"], edit);
    let mut c = Conversation::new(&f.source, &f.app.settings().unwrap()).unwrap();
    c.last_task = Some(id);
    c.save(&f.app).unwrap();
    let server = crate::gui::start_server(&f.app.home, Some(&f.source), 0)
        .await
        .unwrap();
    let mut child = Command::new("node")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/studio-tests/stage.cjs"))
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let input =
        json!({"url":server.url,"path":f.source.join("main.py"),"original":ORIGINAL,"edit":EDIT});
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let status = child.wait().unwrap();
    server.shutdown().await;
    assert!(status.success());
    assert_eq!(content(&f), ORIGINAL);
}

#[test]
fn cleanup_before_apply_discards_only_the_copy() {
    let f = Fixture::new(false);
    fs::create_dir(f.source.join("src")).unwrap();
    fs::write(f.source.join("src/keep.py"), "original").unwrap();
    let (id, copy) = delivered(&f, &["main.py"], edit);
    let preview = f.app.stage_preview(&id, "cleanup").unwrap();
    assert_eq!(preview["unapplied_changes"], true);
    let expected = preview["review_digest"].as_str().unwrap();
    assert!(f.app.stage_commit(&id, "cleanup", "invalid").is_err());
    assert!(copy.is_dir());
    f.app.stage_commit(&id, "cleanup", expected).unwrap();
    assert!(!copy.exists());
    assert_eq!(
        f.app.stage_commit(&id, "cleanup", expected).unwrap()["replayed"],
        true
    );
    assert_eq!(f.app.stage_status(&id).unwrap()["step"], "discarded");
    assert!(f.app.stage_preview(&id, "apply").is_err());
    assert_eq!(content(&f), ORIGINAL);
    assert_eq!(
        fs::read_to_string(f.source.join("src/keep.py")).unwrap(),
        "original"
    );
}

#[test]
fn cleanup_never_removes_unreviewed_files_and_does_not_block_undo() {
    let f = Fixture::new(false);
    let (id, copy) = delivered(&f, &["main.py"], edit);
    let apply = f.app.stage_preview(&id, "apply").unwrap();
    f.app
        .stage_commit(&id, "apply", apply["review_digest"].as_str().unwrap())
        .unwrap();
    let p = f.app.stage_preview(&id, "cleanup").unwrap();
    assert_eq!(p["unapplied_changes"], false);
    let hash = p["review_digest"].as_str().unwrap();
    fs::write(copy.join(".env"), "private").unwrap();
    assert!(f.app.stage_commit(&id, "cleanup", hash).is_err());
    assert_eq!(fs::read_to_string(copy.join(".env")).unwrap(), "private");
    assert!(copy.join("main.py").exists());
    fs::remove_file(copy.join(".env")).unwrap();
    f.app.stage_commit(&id, "cleanup", hash).unwrap();
    assert!(!copy.exists());
    let undo = f.app.stage_preview(&id, "undo").unwrap();
    f.app
        .stage_commit(&id, "undo", undo["review_digest"].as_str().unwrap())
        .unwrap();
    assert_eq!(content(&f), ORIGINAL);
}
#[test]
fn cancelled_pristine_work_can_be_cleaned_but_pending_or_changed_cannot() {
    let f = Fixture::new(false);
    let value = create(&f, &["main.py"]);
    let id = value["task_id"].as_str().unwrap();
    assert!(f.app.stage_preview(id, "cleanup").is_err());
    f.app.cancel(id).unwrap();
    let p = f.app.stage_preview(id, "cleanup").unwrap();
    let path = Path::new(value["workspace"].as_str().unwrap());
    edit(path);
    assert!(
        f.app
            .stage_commit(id, "cleanup", p["review_digest"].as_str().unwrap())
            .is_err()
    );
    assert_eq!(fs::read_to_string(path.join("main.py")).unwrap(), EDIT);
}
