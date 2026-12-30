use acc_model::*;
use serde::{Serialize, de::DeserializeOwned};
use std::fmt::Debug;

fn roundtrip<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: T) {
    let json = serde_json::to_string(&value);
    assert!(json.is_ok(), "serialize failed: {value:?}");
    if let Ok(json) = json {
        let back: Result<T, _> = serde_json::from_str(&json);
        assert!(back.is_ok(), "deserialize failed for {json}");
        if let Ok(back) = back {
            assert_eq!(back, value);
        }
    }
}

#[test]
fn all_audit_event_variants_round_trip() {
    let hash = Sha256::digest(b"audit");
    let events = vec![
        AuditEvent::ProjectCreated { name: "p".into() },
        AuditEvent::ImportCommitted {
            dataset: DatasetId::from_u128(1),
            source_hash: hash,
        },
        AuditEvent::ImportRejected {
            code: "ING-2002".into(),
        },
        AuditEvent::SchemaConfirmed {
            dataset: DatasetId::from_u128(1),
        },
        AuditEvent::QualityRunCompleted {
            run: QualityRunId::from_u128(2),
            findings: 3,
        },
        AuditEvent::SuggestionRejected {
            suggestion: "s".into(),
        },
        AuditEvent::PatchApplied {
            dataset: DatasetId::from_u128(1),
            revision: Revision(2),
        },
        AuditEvent::PatchUndone {
            dataset: DatasetId::from_u128(1),
            revision: Revision(3),
        },
        AuditEvent::PatchRedone {
            dataset: DatasetId::from_u128(1),
            revision: Revision(4),
        },
        AuditEvent::ReconRunCompleted {
            run: RunId::from_u128(5),
            result_hash: hash,
        },
        AuditEvent::ReconDecision {
            run: RunId::from_u128(5),
            seq: 7,
        },
        AuditEvent::ExportCompleted {
            file_name: "x.xlsx".into(),
            sha256: hash,
        },
        AuditEvent::ExportFailed {
            code: "EXP-7001".into(),
        },
        AuditEvent::BackupCreated {
            file_name: "b.zip".into(),
        },
        AuditEvent::MigrationApplied { from: 1, to: 2 },
        AuditEvent::DataPurged { what: "run".into() },
    ];
    for event in events {
        assert!(!event.kind().is_empty());
        roundtrip(event);
    }
}
