use melissa_core_contracts::wire::TaskContractV1;
use melissa_local_store::{ArtifactRequest, LocalStore, StoreConfig, StoreKey};

#[test]
fn inventory_is_task_scoped_sorted_and_metadata_authenticated() {
    let temp = tempfile::tempdir().unwrap();
    let mut store = LocalStore::open(
        temp.path(),
        StoreKey::from_bytes([73; 32]),
        StoreConfig::default(),
    )
    .unwrap();
    let mut contract: TaskContractV1 = serde_json::from_slice(include_bytes!(
        "../../../tests/fixtures/code01/wire/task-contract-v1.json"
    ))
    .unwrap();
    for task in ["task:a", "task:b"] {
        contract.task_id = task.into();
        store.journal_mut().create_task(&contract).unwrap();
    }
    for (task, id) in [
        ("task:a", "artifact:z"),
        ("task:b", "artifact:b"),
        ("task:a", "artifact:a"),
    ] {
        store
            .put_artifact(
                &ArtifactRequest {
                    artifact_id: id.into(),
                    task_id: task.into(),
                    content_type: "text/plain".into(),
                    logical_type: "inventory.fixture".into(),
                    schema_version: "v1".into(),
                    retain_until_ms: 0,
                    legal_hold: true,
                },
                b"evidence",
            )
            .unwrap();
    }
    let listed = store.list_artifacts("task:a").unwrap();
    assert_eq!(
        listed
            .iter()
            .map(|a| a.artifact_id.as_str())
            .collect::<Vec<_>>(),
        ["artifact:a", "artifact:z"]
    );
    assert!(listed.iter().all(|a| a.task_id == "task:a"));
    assert_eq!(store.list_artifacts("task:b").unwrap().len(), 1);
    assert!(store.list_artifacts("task:missing").is_err());
    assert!(store.get_artifact("task:b", "artifact:a").is_err());
    let conn = rusqlite::Connection::open(temp.path().join("store.sqlite3")).unwrap();
    conn.execute(
        "UPDATE artifacts SET content_type='altered' WHERE artifact_id='artifact:a'",
        [],
    )
    .unwrap();
    assert!(store.list_artifacts("task:a").is_err());
}

use melissa_local_store::StoreError;
fn batch_store(root: &std::path::Path) -> LocalStore {
    let mut s = LocalStore::open(
        root,
        StoreKey::from_bytes([61; 32]),
        StoreConfig {
            max_blob_bytes: 1024,
            max_cas_bytes: 1700,
            ..Default::default()
        },
    )
    .unwrap();
    let mut contract: TaskContractV1 = serde_json::from_slice(include_bytes!(
        "../../../tests/fixtures/code01/wire/task-contract-v1.json"
    ))
    .unwrap();
    contract.task_id = "task:batch".into();
    s.journal_mut().create_task(&contract).unwrap();
    s
}
fn item(name: &str, byte: u8) -> (ArtifactRequest, Vec<u8>) {
    (
        ArtifactRequest {
            task_id: "task:batch".into(),
            artifact_id: name.into(),
            content_type: "application/octet-stream".into(),
            logical_type: "test.source".into(),
            schema_version: "v1".into(),
            legal_hold: true,
            retain_until_ms: 0,
        },
        vec![byte; 900],
    )
}
#[test]
fn batch_deduplicates_and_counts_encrypted_orphans_after_rollback() {
    let root = tempfile::tempdir().unwrap();
    let mut s = batch_store(root.path());
    let publish = |s: &mut LocalStore, a, b| {
        s.put_artifact_batch::<StoreError>("task:batch", [Ok(item("a", a)), Ok(item("b", b))])
    };
    assert!(matches!(publish(&mut s, 1, 2), Err(StoreError::Quota(_))));
    assert!(s.list_artifacts("task:batch").unwrap().is_empty());
    assert!(matches!(publish(&mut s, 2, 2), Err(StoreError::Quota(_))));
    publish(&mut s, 1, 1).unwrap();
    assert_eq!(s.list_artifacts("task:batch").unwrap().len(), 2);
    assert_eq!(s.get_artifact("task:batch", "b").unwrap(), vec![1; 900]);
    s.integrity_check().unwrap();
}
#[test]
fn batch_rejects_cross_task_duplicate_or_unreadable_inputs_atomically() {
    let root = tempfile::tempdir().unwrap();
    let mut s = batch_store(root.path());
    let mut other = item("b", 1);
    other.0.task_id = "task:other".into();
    for tail in [
        Ok(other),
        Ok(item("a", 1)),
        Err(StoreError::Conflict("stale source".into())),
    ] {
        assert!(
            s.put_artifact_batch::<StoreError>("task:batch", [Ok(item("a", 1)), tail])
                .is_err()
        );
        assert!(s.list_artifacts("task:batch").unwrap().is_empty());
    }
}
#[test]
fn batch_detects_ciphertext_change_before_metadata_commit() {
    let root = tempfile::tempdir().unwrap();
    let mut s = batch_store(root.path());
    let mut produced = false;
    let stream = std::iter::from_fn(|| {
        if !produced {
            produced = true;
            return Some(Ok(item("a", 2)));
        }
        let file = std::fs::read_dir(root.path().join("cas/blobs"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let mut body = std::fs::read(&file).unwrap();
        *body.last_mut().unwrap() ^= 1;
        std::fs::write(file, body).unwrap();
        None
    });
    assert!(
        s.put_artifact_batch::<StoreError>("task:batch", stream)
            .is_err()
    );
    assert!(s.list_artifacts("task:batch").unwrap().is_empty());
}
