use super::cases;
use super::suite;

static SCHEMA_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn require_test_url() -> String {
    match std::env::var("PALACE_TEST_POSTGRES_URL") {
        Ok(value) if !value.is_empty() => value,
        _ => panic!("PALACE_TEST_POSTGRES_URL must be set to run Postgres tests"),
    }
}

struct Postgres {
    base_url: String,
    schema: String,
}

impl cases::Harness for Postgres {
    fn new() -> Self {
        let base_url = require_test_url();
        let n = SCHEMA_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let schema = format!("palace_{}_{n}", std::process::id());
        let mut admin = postgres::Client::connect(&base_url, postgres::NoTls).unwrap();
        admin
            .batch_execute(&format!("CREATE SCHEMA {schema}"))
            .unwrap();
        Postgres { base_url, schema }
    }

    fn open(&self) -> palace::Palace {
        let sep = if self.base_url.contains('?') { "&" } else { "?" };
        let url = format!(
            "{}{sep}options=-csearch_path={}",
            self.base_url, self.schema
        );
        palace::Palace::open_postgres(&url).unwrap()
    }

    fn worlds_rows(&self, palace: &palace::Palace, world: &str) -> i64 {
        palace.probe_worlds_rows(world).unwrap()
    }

    fn fact_rows(&self, palace: &palace::Palace, world: &str) -> Vec<palace::FactRow> {
        palace.probe_fact_rows(world).unwrap()
    }

    fn overwrite_fact_payload(
        &self,
        palace: &palace::Palace,
        world: &str,
        fact_id: u64,
        payload: &[u8],
    ) {
        palace
            .probe_overwrite_fact_payload(world, fact_id, payload)
            .unwrap()
    }
}

impl Drop for Postgres {
    fn drop(&mut self) {
        if let Ok(mut admin) = postgres::Client::connect(&self.base_url, postgres::NoTls) {
            let _ = admin.batch_execute(&format!("DROP SCHEMA IF EXISTS {} CASCADE", self.schema));
        }
    }
}

suite::conformance_suite!(Postgres);

#[test]
fn cross_backend_round_trip_sqlite_postgres_sqlite() {
    use cases::Harness;
    use palace::{AssertRequest, InvalidateRequest, Position, RecallRequest, RevertRequest};

    let first_dir = tempfile::tempdir().unwrap();
    let first = palace::Palace::open_sqlite(first_dir.path().join("store.sqlite3")).unwrap();
    let world = "transfer-round-trip";
    let asserted = first
        .assert(AssertRequest {
            world: world.into(),
            observer: "rand".into(),
            subject: "moiraine".into(),
            key: Some("slot".into()),
            at: Position::from_vec(vec![1]),
            payload: vec![0, 255],
        })
        .unwrap();
    first
        .assert(AssertRequest {
            world: world.into(),
            observer: "rand".into(),
            subject: "moiraine".into(),
            key: Some("slot".into()),
            at: Position::from_vec(vec![4]),
            payload: b"later".to_vec(),
        })
        .unwrap();
    let ended = first
        .invalidate(InvalidateRequest {
            world: world.into(),
            fact_id: asserted.fact_id,
            at: Position::from_vec(vec![2]),
        })
        .unwrap();
    first
        .revert(RevertRequest {
            world: world.into(),
            seq: ended.seq,
        })
        .unwrap();

    let postgres_store = Postgres::new();
    let middle = postgres_store.open();
    assert_eq!(
        middle
            .import(world, &first.export(world).unwrap())
            .unwrap()
            .head_seq,
        4
    );
    let last_dir = tempfile::tempdir().unwrap();
    let last = palace::Palace::open_sqlite(last_dir.path().join("store.sqlite3")).unwrap();
    assert_eq!(
        last.import(world, &middle.export(world).unwrap())
            .unwrap()
            .head_seq,
        4
    );

    for seq in [None, Some(0), Some(1), Some(3), Some(4)] {
        for at in [1, 2, 4, 5] {
            let request = RecallRequest {
                world: world.into(),
                observer: "rand".into(),
                subject: "moiraine".into(),
                at: Position::from_vec(vec![at]),
                with_previous: true,
                as_of_seq: seq,
            };
            assert_eq!(
                super::canonical::encode_recall(&first.recall(request.clone()).unwrap()),
                super::canonical::encode_recall(&last.recall(request).unwrap())
            );
        }
    }
    let ids =
        |rows: Vec<palace::FactRow>| rows.into_iter().map(|row| row.fact_id).collect::<Vec<_>>();
    assert_eq!(
        ids(first.probe_fact_rows(world).unwrap()),
        ids(last.probe_fact_rows(world).unwrap())
    );
}
