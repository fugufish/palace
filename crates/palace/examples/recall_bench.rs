use std::error::Error;
use std::io;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use palace::{AssertRequest, Palace, Position, RecallRequest};

const FACTS: usize = 10_000;
const WORLD: &str = "benchmark";
const OBSERVER: &str = "observer";
const SUBJECT: &str = "subject";
const PAYLOAD: &[u8; 8] = b"payload0";

struct SchemaGuard {
    admin: postgres::Client,
    name: String,
    active: bool,
}

impl SchemaGuard {
    fn create(base_url: &str) -> Result<Self, Box<dyn Error>> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let name = format!("palace_recall_bench_{}_{nonce}", std::process::id());
        let mut admin = postgres::Client::connect(base_url, postgres::NoTls)?;
        admin.batch_execute(&format!("CREATE SCHEMA {name}"))?;
        Ok(Self {
            admin,
            name,
            active: true,
        })
    }

    fn cleanup(mut self) -> Result<(), postgres::Error> {
        self.admin
            .batch_execute(&format!("DROP SCHEMA {} CASCADE", self.name))?;
        self.active = false;
        Ok(())
    }
}

impl Drop for SchemaGuard {
    fn drop(&mut self) {
        if self.active
            && let Err(error) = self
                .admin
                .batch_execute(&format!("DROP SCHEMA IF EXISTS {} CASCADE", self.name))
        {
            eprintln!("failed to clean up benchmark schema {}: {error}", self.name);
        }
    }
}

fn measure(palace: &Palace) -> Result<Duration, Box<dyn Error>> {
    for index in 0..FACTS {
        palace.assert(AssertRequest {
            world: WORLD.into(),
            observer: OBSERVER.into(),
            subject: SUBJECT.into(),
            key: Some(format!("k{index}")),
            at: Position::from_slice(&[0]),
            payload: PAYLOAD.to_vec(),
        })?;
    }

    let request = RecallRequest {
        world: WORLD.into(),
        observer: OBSERVER.into(),
        subject: SUBJECT.into(),
        at: Position::from_slice(&[0]),
        with_previous: false,
        as_of_seq: None,
    };
    let warmup = palace.recall(request.clone())?;
    if warmup.memories.len() != FACTS {
        return Err(io::Error::other(format!(
            "warm-up recall returned {} facts, expected {FACTS}",
            warmup.memories.len()
        ))
        .into());
    }

    let start = Instant::now();
    let measured = palace.recall(request)?;
    let elapsed = start.elapsed();
    if measured.memories.len() != FACTS {
        return Err(io::Error::other(format!(
            "measured recall returned {} facts, expected {FACTS}",
            measured.memories.len()
        ))
        .into());
    }
    Ok(elapsed)
}

fn run() -> Result<(), Box<dyn Error>> {
    let base_url = std::env::var("PALACE_TEST_POSTGRES_URL")
        .ok()
        .filter(|url| !url.is_empty())
        .ok_or_else(|| io::Error::other("PALACE_TEST_POSTGRES_URL must be set"))?;

    let sqlite_dir = tempfile::tempdir()?;
    let sqlite = Palace::open_sqlite(sqlite_dir.path().join("recall.sqlite"))?;
    let sqlite_elapsed = measure(&sqlite)?;
    drop(sqlite);

    let schema = SchemaGuard::create(&base_url)?;
    let separator = if base_url.contains('?') { "&" } else { "?" };
    let url = format!("{base_url}{separator}options=-csearch_path={}", schema.name);
    let postgres = Palace::open_postgres(&url)?;
    let postgres_result = measure(&postgres);
    drop(postgres);
    let postgres_elapsed = postgres_result?;
    schema.cleanup()?;

    println!("sqlite facts={FACTS} elapsed={sqlite_elapsed:?}");
    println!("postgres facts={FACTS} elapsed={postgres_elapsed:?}");
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("recall_bench: {error}");
        std::process::exit(1);
    }
}
