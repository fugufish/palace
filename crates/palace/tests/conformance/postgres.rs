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
