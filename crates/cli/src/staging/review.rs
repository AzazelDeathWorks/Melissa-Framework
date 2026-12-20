//! A second, exact, operator-approved transaction over the original project.
//! No model calls. The intent is durable before the first native file effect.
use super::*;
use crate::{
    app::{bytes, decode, nonce, now, put},
    continuity::{settled, undo::Effect},
    digest,
};
use melissa_core_contracts::{CompletionEvidence, TaskState};
use melissa_local_store::{LocalStore, StoreError};
use melissa_repository::{
    ByteEdit, FileMutation, FilePatch, MutationProposal, PatchBroker, PatchPolicy, PatchProposal,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    review_digest: String,
    child: String,
    after: RepositorySnapshot,
}

fn exists(store: &LocalStore, id: &str, key: &str) -> Result<bool> {
    match store.artifact_metadata(id, key) {
        Ok(_) => Ok(true),
        Err(StoreError::NotFound(_)) => Ok(false),
        Err(e) => Err(e.into()),
    }
}
fn receipt(store: &LocalStore, id: &str, op: &str) -> Result<Option<Receipt>> {
    let key = format!("stage:{op}:receipt");
    if !exists(store, id, &key)? {
        return Ok(None);
    }
    decode(&store.get_artifact(id, &key)?).map(Some)
}
fn next(store: &LocalStore, id: &str) -> Result<&'static str> {
    for op in ["apply", "undo"] {
        if !exists(store, id, &format!("stage:{op}:receipt"))? {
            if exists(store, id, &format!("stage:{op}:intent"))? {
                return Ok("reconcile");
            }
            return Ok(op);
        }
    }
    Ok("undone")
}
fn operation(op: &str) -> Result<()> {
    match op {
        "apply" | "undo" => Ok(()),
        _ => Err(Error::Usage("İşlem apply veya undo olmalı.")),
    }
}
fn verified(store: &LocalStore, id: &str) -> Result<String> {
    let t = store.journal().task(id)?;
    if t.record.state != TaskState::Completed {
        return Err(Error::Denied(
            "Önce çalışma kopyasındaki kontroller tamamlanmalı.",
        ));
    }
    let a = store
        .list_artifacts(id)?
        .into_iter()
        .find(|a| {
            a.logical_type == "cli.verified.task.delivery"
                && Some(&a.digest) == t.record.final_artifact_digest.as_ref()
        })
        .ok_or(Error::Denied("Doğrulanmış teslim kaydı yok."))?;
    let proof: Value = decode(&store.get_artifact(id, &a.artifact_id)?)?;
    if proof["schema_version"] != "melissa.cli-task-delivery/v1"
        || proof["task_id"] != id
        || proof["protected_checks_passed"] != true
        || proof["protected_checks_kind"] != "host_source_bound_project_checks"
    {
        return Err(Error::Denied("Proje kontrolleri doğrulanamadı."));
    }
    Ok(proof["source_digest"]
        .as_str()
        .ok_or(Error::Store)?
        .to_owned())
}

struct Plan {
    repo: Repository,
    current: RepositorySnapshot,
    desired: RepositorySnapshot,
    paths: BTreeSet<String>,
    effects: Vec<Effect>,
    preview: Value,
    profile: String,
    protected: BTreeSet<String>,
}

fn text(raw: &[u8]) -> Result<&str> {
    std::str::from_utf8(raw)
        .ok()
        .filter(|s| !s.contains('\0'))
        .ok_or(Error::Denied("Yalnız UTF-8 metin dosyaları incelenebilir."))
}

fn plan(app: &App, store: &LocalStore, id: &str, op: &str) -> Result<Plan> {
    operation(op)?;
    if exists(store, id, DISPOSE_INTENT)? && (op == "apply" || !exists(store, id, DISPOSE_RECEIPT)?)
    {
        return Err(Error::Conflict("Kopya temizlendi veya temizlik kesildi."));
    }
    settled(app, store, id)?;
    let w = app.workspace(store, id)?;
    let origin = w
        .origin
        .as_ref()
        .ok_or(Error::Denied("Ayrı kopya bulunamadı."))?;
    let source_digest = verified(store, id)?;
    match next(store, id)? {
        "reconcile" => {
            return Err(Error::Reconciliation(
                "Yarım kalan aktarımı incele. Otomatik tekrar engellendi.",
            ));
        }
        action if action != op => return Err(Error::Conflict("Bu işlem artık geçerli değil.")),
        _ => {}
    }
    let repo = origin.open(app)?;
    let cancel = AtomicBool::new(false);
    let (current, desired, copy) = if op == "apply" {
        let copy = app.source(&w)?;
        let snapshot = copy.snapshot_metadata(&cancel)?;
        if snapshot.digest != source_digest {
            return Err(Error::Conflict(
                "Doğrulama sonrasında çalışma kopyası değişti.",
            ));
        }
        (origin.snapshot.clone(), snapshot, Some(copy))
    } else {
        // The encrypted baseline, not the potentially discarded copy, owns undo.
        let applied = receipt(store, id, "apply")?.ok_or(Error::Store)?;
        (applied.after, origin.snapshot.clone(), None)
    };
    repo.validate_metadata(&current, &cancel)
        .map_err(|_| Error::Conflict("Ana proje değişti. Güncel dosyaların üzerine yazılmadı."))?;
    let recipe = app.execution(store, id)?.ok_or(Error::Store)?.recipe;
    let allowed = crate::project::task::effective_writes(app, id, &recipe)?;
    let profile = recipe
        .agents
        .iter()
        .find(|a| a.write)
        .ok_or(Error::Denied("Yazma yetkisi yok."))?
        .profile
        .clone();
    let protected = recipe.protected_paths;
    let old = contents(&current);
    let new = contents(&desired);
    let paths: BTreeSet<String> = old
        .keys()
        .chain(new.keys())
        .copied()
        .filter(|p| old.get(*p) != new.get(*p))
        .map(str::to_owned)
        .collect();
    if paths.is_empty() {
        return Err(Error::Conflict("Aktarılacak dosya değişikliği yok."));
    }
    if paths.len() > 128 {
        return Err(Error::Denied("Önizleme en fazla 128 dosya içerebilir."));
    }
    let mut changes = vec![];
    let mut effects = vec![];
    let mut patches = vec![];
    let mut size = 0;
    for path in &paths {
        if !allowed.contains(path)
            || path.split('/').any(|p| p.eq_ignore_ascii_case("AGENTS.md"))
            || protected.iter().any(|p| {
                let lower = path.to_ascii_lowercase();
                lower == p.to_ascii_lowercase()
                    || lower.starts_with(&(p.to_ascii_lowercase() + "/"))
            })
        {
            return Err(Error::Denied("Değişiklik onaylı dosya kapsamını aşıyor."));
        }
        repo.source_visibility().check(path)?;
        let previous = if old.contains_key(path.as_str()) {
            let (version, data) = repo.read(path)?;
            if !current.files.contains(&version) {
                return Err(Error::Conflict("Dosya inceleme sırasında değişti."));
            }
            Some((version, data))
        } else {
            None
        };
        let replacement = if let Some(hash) = new.get(path.as_str()) {
            let raw = if let Some(copy) = &copy {
                copy.read(path)?.1
            } else {
                store.get_artifact(id, w.files.get(path).ok_or(Error::Store)?)?
            };
            if digest(&raw) != *hash {
                return Err(Error::Conflict("Hedef içerik doğrulanamadı."));
            }
            Some(raw)
        } else {
            None
        };
        size +=
            previous.as_ref().map_or(0, |v| v.1.len()) + replacement.as_ref().map_or(0, Vec::len);
        if size > 1024 * 1024 {
            return Err(Error::Denied("Önizleme 1 MiB sınırını aşıyor."));
        }
        let before = previous.as_ref().map(|v| text(&v.1)).transpose()?;
        let after = replacement.as_deref().map(text).transpose()?;
        changes.push(json!({"path":path,"kind":if before.is_none(){"create"}else if after.is_none(){"delete"}else{"edit"},
            "before":before,"after":after,"before_digest":old.get(path.as_str()),"after_digest":new.get(path.as_str())}));
        let mutation = match (previous, replacement) {
            (Some((before, expected)), Some(replacement)) => {
                patches.push(FilePatch {
                    before,
                    edits: vec![ByteEdit {
                        start: 0,
                        end: expected.len() as u64,
                        expected,
                        replacement,
                    }],
                });
                continue;
            }
            (Some((before, _)), None) => FileMutation::Delete { before },
            (None, Some(bytes)) => FileMutation::Create {
                destination: repo.absent_path(path)?,
                bytes,
            },
            _ => return Err(Error::Store),
        };
        effects.push(Effect::Mutation {
            proposal: MutationProposal {
                schema_version: "melissa.repository-mutation/v1".into(),
                root_identity: repo.root_identity().into(),
                mutation,
            },
        });
    }
    if !patches.is_empty() {
        let proposal = PatchProposal {
            schema_version: "melissa.repository-patch/v1".into(),
            root_identity: repo.root_identity().into(),
            files: patches,
        };
        proposal.validate(repo.limits())?;
        effects.insert(0, Effect::Patch { proposal });
    }
    let mut hash = blake3::Hasher::new();
    serde_json::to_writer(
        &mut hash,
        &(
            "melissa.stage-review/v1",
            id,
            op,
            &origin.root,
            &current.digest,
            &desired.digest,
            &source_digest,
            &effects,
            &allowed,
            &protected,
            &profile,
        ),
    )
    .map_err(|_| Error::Store)?;
    let review_digest = format!("blake3:{}", hash.finalize().to_hex());
    let preview = json!({"task_id":id,"operation":op,"origin":origin.root,"review_digest":review_digest,
        "changes":changes,"source_digest":current.digest,"verified_copy_digest":source_digest,"multi_operation_atomic":false});
    Ok(Plan {
        repo,
        current,
        desired,
        paths,
        effects,
        preview,
        profile,
        protected,
    })
}

impl App {
    pub fn stage_status(&self, id: &str) -> Result<Value> {
        let store = self.store(id)?;
        let w = self.workspace(&store, id)?;
        let Some(origin) = w.origin else {
            return Ok(Value::Null);
        };
        let state = store.journal().task(id)?.record.state;
        let cleanup_started = exists(&store, id, DISPOSE_INTENT)?;
        let cleaned = exists(&store, id, DISPOSE_RECEIPT)?;
        let step = if state == TaskState::Completed {
            next(&store, id)?
        } else {
            "waiting"
        };
        let step = if cleanup_started && !cleaned {
            "reconcile"
        } else if cleaned && (step == "apply" || step == "waiting") {
            "discarded"
        } else {
            step
        };
        Ok(
            json!({"task_id":id,"origin":origin.root,"step":step,"state":state,
            "can_cleanup":state.is_terminal()&&!cleanup_started&&step!="reconcile","cleaned":cleaned}),
        )
    }
    pub fn stage_preview(&self, id: &str, op: &str) -> Result<Value> {
        self.stage_request(id, op, None, None)
    }
    pub fn stage_commit(&self, id: &str, op: &str, expected: &str) -> Result<Value> {
        self.stage_request(id, op, Some(expected), None)
    }
    // Hold a single authenticated store across the GUI's workspace check,
    // review and write. Avoid a second full encrypted inventory scan.
    pub(crate) fn stage_request(
        &self,
        id: &str,
        op: &str,
        expected: Option<&str>,
        root: Option<&Path>,
    ) -> Result<Value> {
        let mut store = self.store(id)?;
        if let Some(root) = root
            && self
                .workspace(&store, id)?
                .origin
                .as_ref()
                .map(|o| o.root.as_path())
                != Some(root)
        {
            return Err(Error::Conflict("Görev farklı bir projeye ait."));
        }
        let Some(expected) = expected else {
            return if op == "cleanup" {
                Ok(cleanup(self, &store, id)?.review)
            } else {
                Ok(plan(self, &store, id, op)?.preview)
            };
        };
        if op == "cleanup" {
            return dispose(self, &mut store, id, expected);
        }
        operation(op)?;
        if let Some(prior) = receipt(&store, id, op)? {
            if prior.review_digest != expected || (op == "apply" && next(&store, id)? != "undo") {
                return Err(Error::Conflict("Eski onay tekrar kullanılamaz."));
            }
            return Ok(
                json!({"task_id":id,"operation":op,"child":prior.child,"replayed":true,"after_digest":prior.after.digest}),
            );
        }
        let p = plan(self, &store, id, op)?;
        if p.preview["review_digest"] != expected {
            return Err(Error::Conflict("İncelenen değişiklikler eşleşmedi."));
        }
        let child = format!("stage:{}", nonce()?);
        let authorization = format!("authorization:{}", nonce()?);
        let mut contract = store.journal().task(id)?.contract;
        contract.task_id = child.clone();
        contract.goal = format!("Operator-approved project {op} of verified changes for {id}");
        contract.input_snapshot_digest = p.current.digest.clone();
        contract.acceptance_contract_digest = expected.into();
        contract.authorization_refs = vec![authorization.clone()];
        contract.workspace_ref = format!("workspace:{}", nonce()?);
        contract.allowed_resource_ids = vec![contract.workspace_ref.clone()];
        contract.allowed_effects = vec![
            "workspace.read".into(),
            "workspace.apply_patch_scoped".into(),
            "evidence.append".into(),
        ];
        contract.limits.max_cost_micro_usd = 0;
        let policy = PatchPolicy {
            task_id: child.clone(),
            principal_id: "cli:operator".into(),
            profile_id: p.profile,
            resource_id: contract.workspace_ref.clone(),
            authorization_ref: authorization,
            expires_at_ms: now()?.saturating_add(60000),
            epoch: 1,
            writable_paths: p.paths,
            protected_paths: p.protected,
        };
        store.journal_mut().create_task(&contract)?;
        for state in [
            TaskState::Planned,
            TaskState::AwaitingApproval,
            TaskState::Queued,
            TaskState::Leased,
            TaskState::Running,
        ] {
            let version = store.journal().task(&child)?.record.version;
            store.transition_task(&child, version, state, None)?;
        }
        PatchBroker::new(&p.repo, &mut store, policy.clone())?;
        let cancel = AtomicBool::new(false);
        p.repo.validate_metadata(&p.current, &cancel)?;
        put(
            &mut store,
            id,
            &format!("stage:{op}:intent"),
            "stage.intent",
            &bytes(&json!({"child":child,"review_digest":expected,
            "source":p.current.digest,"target":p.desired.digest,"paths":policy.writable_paths,"automatic_retry":false}))?,
        )?;
        let applied = (|| -> Result<Receipt> {
            let mut receipts = vec![];
            for effect in p.effects {
                let invocation = format!("stage:{}", nonce()?);
                let attempt = format!("attempt:{invocation}");
                let mut broker = PatchBroker::new(&p.repo, &mut store, policy.clone())?;
                let value = match effect {
                    Effect::Patch { proposal } => {
                        let permit = broker.authorize(&invocation, &attempt, proposal)?;
                        serde_json::to_value(broker.execute(permit, &cancel)?)
                    }
                    Effect::Mutation { proposal } => {
                        let permit = broker.authorize_mutation(&invocation, &attempt, proposal)?;
                        serde_json::to_value(broker.execute_mutation(permit, &cancel)?)
                    }
                }
                .map_err(|_| Error::Store)?;
                receipts.push(value);
            }
            let after = p.repo.snapshot_metadata(&cancel)?;
            if contents(&after) != contents(&p.desired) {
                return Err(Error::Conflict("Uygulama sonrası içerik farklı."));
            }
            let proof = format!("{child}:proof");
            put(
                &mut store,
                &child,
                &proof,
                "stage.proof",
                &bytes(&json!({"review_digest":expected,"after":after.digest,
                "native_receipts":receipts,"multi_operation_atomic":false,"model_calls":0}))?,
            )?;
            let version = store.journal().task(&child)?.record.version;
            let selected = store.set_final_artifact(&child, version, &proof)?;
            let verifying = store.transition_task(
                &child,
                selected.record.version,
                TaskState::Verifying,
                None,
            )?;
            let hash = store.artifact_metadata(&child, &proof)?.digest;
            store.transition_task(
                &child,
                verifying.record.version,
                TaskState::Completed,
                Some(&CompletionEvidence {
                    task_id: child.clone(),
                    acceptance_digest: expected.into(),
                    final_digest: hash.clone(),
                    verified_digest: hash,
                    verifier_run_id: format!("stage:{op}:{}", nonce()?),
                    protected_checks_passed: true,
                    actual_tool_run: true,
                    raw_artifact_refs: vec![proof],
                }),
            )?;
            let record = Receipt {
                review_digest: expected.into(),
                child: child.clone(),
                after,
            };
            put(
                &mut store,
                id,
                &format!("stage:{op}:receipt"),
                "stage.receipt",
                &bytes(&record)?,
            )?;
            Ok(record)
        })();
        match applied {
            Ok(record) => Ok(
                json!({"task_id":id,"operation":op,"child":child,"replayed":false,"after_digest":record.after.digest}),
            ),
            Err(err) => {
                let _ = put(
                    &mut store,
                    id,
                    &format!("stage:{op}:error"),
                    "stage.error",
                    &bytes(&json!({"child":child,"reason":err.to_string()}))?,
                );
                Err(Error::Reconciliation(
                    "Aktarım tamamlanamadı. Dosyaları ve işlem kaydını incele. Otomatik tekrar engellendi.",
                ))
            }
        }
    }
}

const DISPOSE_INTENT: &str = "stage:cleanup:intent";
const DISPOSE_RECEIPT: &str = "stage:cleanup:receipt";
struct Cleanup {
    copy: Repository,
    snapshot: RepositorySnapshot,
    inventory: String,
    review: Value,
}
fn cleanup(app: &App, store: &LocalStore, id: &str) -> Result<Cleanup> {
    settled(app, store, id)?;
    let t = store.journal().task(id)?;
    if !t.record.state.is_terminal()
        || next(store, id)? == "reconcile"
        || exists(store, id, DISPOSE_INTENT)?
    {
        return Err(Error::Denied(
            "Temizleme için görev durmalı ve önceki işlemler kesinleşmeli.",
        ));
    }
    let w = app.workspace(store, id)?;
    let origin = w.origin.as_ref().ok_or(Error::Denied("Ayrı kopya yok."))?;
    let copy = app.source(&w)?;
    if copy.root_path().parent() != app.home.parent()
        || copy.root_identity() == origin.snapshot.root_identity
        || copy.root_path() == origin.root
    {
        return Err(Error::Denied("Çalışma kopyası kimliği geçersiz."));
    }
    let snapshot = copy.snapshot_metadata(&AtomicBool::new(false))?;
    if t.record.state == TaskState::Completed {
        if snapshot.digest != verified(store, id)? {
            return Err(Error::Conflict(
                "Teslimden sonra kopyada yeni düzenleme var.",
            ));
        }
    } else if snapshot != w.snapshot {
        return Err(Error::Conflict(
            "Tamamlanmayan görevde düzenleme var. Kopya korunuyor.",
        ));
    }
    let inventory = copy.disposable_inventory(&snapshot)?;
    let step = next(store, id)?;
    let review_digest = digest(&bytes(&(
        "melissa.cleanup/v1",
        id,
        &w.root,
        &snapshot.digest,
        &inventory,
        step,
        t.record.state,
    ))?);
    let review = json!({"operation":"cleanup","task_id":id,"origin":origin.root,"copy":w.root,
        "file_count":snapshot.files.len(),"bytes":snapshot.total_bytes,"review_digest":review_digest,
        "unapplied_changes": step=="apply" && contents(&snapshot)!=contents(&w.snapshot),
        "removes_original":false,"removes_encrypted_history":false});
    Ok(Cleanup {
        copy,
        snapshot,
        inventory,
        review,
    })
}
fn dispose(app: &App, store: &mut LocalStore, id: &str, expected: &str) -> Result<Value> {
    if exists(store, id, DISPOSE_RECEIPT)? {
        let mut record: Value = decode(&store.get_artifact(id, DISPOSE_RECEIPT)?)?;
        if record["review_digest"] != expected {
            return Err(Error::Conflict("Eski temizleme onayı."));
        }
        record["replayed"] = json!(true);
        return Ok(record);
    }
    let p = cleanup(app, store, id)?;
    if p.review["review_digest"] != expected {
        return Err(Error::Conflict("Temizleme incelemesi eşleşmedi."));
    }
    put(
        store,
        id,
        DISPOSE_INTENT,
        "stage.cleanup-intent",
        &bytes(&p.review)?,
    )?;
    p.copy
        .dispose_copy(&p.snapshot, &p.inventory)
        .map_err(|_| {
            Error::Reconciliation("Temizleme yarıda kaldı. Kalan dosyaları kontrol et.")
        })?;
    let record =
        json!({"task_id":id,"operation":"cleanup","review_digest":expected,"replayed":false});
    put(
        store,
        id,
        DISPOSE_RECEIPT,
        "stage.cleanup-receipt",
        &bytes(&record)?,
    )?;
    Ok(record)
}
