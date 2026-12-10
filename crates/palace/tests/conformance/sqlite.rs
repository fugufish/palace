use super::cases;
use super::suite;

struct Sqlite {
    dir: tempfile::TempDir,
}

impl cases::Harness for Sqlite {
    fn new() -> Self {
        Sqlite {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn open(&self) -> palace::Palace {
        palace::Palace::open_sqlite(self.dir.path().join("store.sqlite3")).unwrap()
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

suite::conformance_suite!(Sqlite);
