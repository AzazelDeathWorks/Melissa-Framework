//! Host-observed page coverage. A model's claim to have read evidence is not
//! sufficient. Receipts are immutable, lease/source/content bound and survive
//! continuation. Coverage proves delivery, not that a model understood it.
use crate::{
    Error, Result,
    app::{bytes, decode, put},
    digest,
};
use melissa_local_store::{LocalStore, StoreError};
use melissa_workflow::scheduler::WorkPacket;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub(crate) const POLICY: &str = "melissa.review-evidence/v1";

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Read {
    run: String,
    source: String,
    artifact: String,
    digest: String,
    bytes: u64,
    start: u64,
    end: u64,
}
struct Evidence {
    digest: String,
    bytes: u64,
    ranges: Vec<(u64, u64)>,
}
pub(crate) struct Review {
    run: String,
    source: String,
    required: BTreeMap<String, Evidence>,
}
impl Review {
    /// A required reference was authorized by the immutable active handoff.
    /// A newer ledger observation must not revoke that lease's read access.
    pub(crate) fn authorizes(&self, artifact: &str) -> bool {
        self.required.contains_key(artifact)
    }
    pub(crate) fn matches_source(&self, source: &str) -> bool {
        self.source == source
    }
    pub(crate) fn open(store: &LocalStore, packet: &WorkPacket) -> Result<Option<Self>> {
        if !matches!(
            packet.node.profile.as_str(),
            "melissa.code.reviewer" | "melissa.code.security-reviewer"
        ) || !packet.node.literal_input["instructions"]
            .as_str()
            .is_some_and(|s| s.contains(POLICY))
        {
            return Ok(None);
        }
        let Some(handoff) = &packet.specialist_handoff else {
            return Ok(None);
        };
        let mut required = BTreeMap::new();
        let references = handoff
            .candidate_summaries
            .iter()
            .filter(|s| s.truncated || s.profile == "melissa.code.test-engineer")
            .map(|s| &s.native_evidence_ref)
            .chain(handoff.observation_refs.values());
        for reference in references {
            let metadata = store.artifact_metadata(&packet.parent_task.task_id, reference)?;
            required.insert(
                reference.clone(),
                Evidence {
                    digest: metadata.digest,
                    bytes: metadata.plain_bytes,
                    ranges: vec![],
                },
            );
        }
        let mut review = Self {
            run: packet.lease.run.clone(),
            source: handoff.source_version.clone(),
            required,
        };
        let prefix = format!("cli:review-read:{}:", review.run);
        for metadata in store.list_artifacts(&packet.parent_task.task_id)? {
            if metadata.artifact_id.starts_with(&prefix) {
                let read: Read = decode(
                    &store.get_artifact(&packet.parent_task.task_id, &metadata.artifact_id)?,
                )?;
                review.apply(&read)?;
            }
        }
        Ok(Some(review))
    }
    fn apply(&mut self, read: &Read) -> Result {
        if read.run != self.run || read.source != self.source {
            return Err(Error::Store);
        }
        let Some(evidence) = self.required.get_mut(&read.artifact) else {
            return Err(Error::Store);
        };
        if evidence.digest != read.digest
            || evidence.bytes != read.bytes
            || read.start > read.end
            || read.end > evidence.bytes
        {
            return Err(Error::Store);
        }
        evidence.ranges.push((read.start, read.end));
        evidence.ranges.sort_unstable();
        // Coalesce now, rather than retaining unbounded duplicate read ranges.
        let mut merged: Vec<(u64, u64)> = Vec::new();
        for &(start, end) in &evidence.ranges {
            if let Some(last) = merged.last_mut().filter(|last| last.1 >= start) {
                last.1 = last.1.max(end);
            } else {
                merged.push((start, end));
            }
        }
        evidence.ranges = merged;
        Ok(())
    }
    pub(crate) fn record(
        &mut self,
        store: &mut LocalStore,
        task: &str,
        artifact: &str,
        raw: &[u8],
        start: usize,
        end: usize,
    ) -> Result {
        if !self.required.contains_key(artifact) {
            return Ok(());
        }
        let read = Read {
            run: self.run.clone(),
            source: self.source.clone(),
            artifact: artifact.into(),
            digest: digest(raw),
            bytes: raw.len() as u64,
            start: start as u64,
            end: end as u64,
        };
        let payload = bytes(&read)?;
        let id = format!("cli:review-read:{}:{}", self.run, digest(&payload));
        match store.get_artifact(task, &id) {
            Ok(previous) if previous == payload => {}
            Ok(_) => return Err(Error::Store),
            Err(StoreError::NotFound(_)) => put(store, task, &id, "review.read", &payload)?,
            Err(e) => return Err(e.into()),
        }
        self.apply(&read)
    }
    pub(crate) fn pending(&self) -> serde_json::Value {
        serde_json::json!(self.required.iter().filter(|(_, evidence)| {
            evidence.bytes > 0 && evidence.ranges.as_slice() != [(0,evidence.bytes)]
        }).map(|(reference, evidence)| {
            let offset = evidence.ranges.first().filter(|range| range.0 == 0).map_or(0, |range| range.1);
            serde_json::json!({"artifact_id":reference,"digest":evidence.digest,"total_bytes":evidence.bytes,
                "reader":"task_evidence_read","arguments":{"artifact_id":reference,"offset":offset,"max_bytes":16384}})
        }).collect::<Vec<_>>())
    }
    /// The admitted prompt must remain byte-identical on continuation. Read
    /// progress belongs only in tool observations, never in prepared context.
    pub(crate) fn manifest(&self) -> serde_json::Value {
        serde_json::json!(self.required.iter().map(|(reference,evidence)| {
            serde_json::json!({"artifact_id":reference,"digest":evidence.digest,"total_bytes":evidence.bytes,
                "reader":"task_evidence_read","arguments":{"artifact_id":reference,"offset":0,"max_bytes":16384}})
        }).collect::<Vec<_>>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn review() -> Review {
        Review {
            run: "run".into(),
            source: "source".into(),
            required: BTreeMap::from([(
                "proof".into(),
                Evidence {
                    digest: digest(b"test"),
                    bytes: 4,
                    ranges: vec![],
                },
            )]),
        }
    }
    fn read(start: u64, end: u64) -> Read {
        Read {
            run: "run".into(),
            source: "source".into(),
            artifact: "proof".into(),
            digest: digest(b"test"),
            bytes: 4,
            start,
            end,
        }
    }
    #[test]
    fn out_of_order_overlapping_pages_require_the_whole_evidence() {
        let mut r = review();
        r.apply(&read(2, 4)).unwrap();
        assert_eq!(r.pending()[0]["arguments"]["offset"], 0);
        r.apply(&read(0, 1)).unwrap();
        assert_eq!(r.pending()[0]["arguments"]["offset"], 1);
        r.apply(&read(1, 3)).unwrap();
        assert_eq!(r.pending(), serde_json::json!([]));
        r.apply(&read(0, 4)).unwrap();
        assert_eq!(r.required["proof"].ranges.len(), 1);
    }
    #[test]
    fn another_lease_source_content_or_invalid_range_never_counts() {
        for field in [
            "run", "source", "digest", "artifact", "bytes", "start", "end",
        ] {
            let mut v = serde_json::to_value(read(0, 4)).unwrap();
            v[field] = match field {
                "bytes" => 5.into(),
                "start" => 5.into(),
                "end" => 10.into(),
                _ => "forged".into(),
            };
            assert!(
                review().apply(&serde_json::from_value(v).unwrap()).is_err(),
                "{field}"
            );
        }
    }
}
