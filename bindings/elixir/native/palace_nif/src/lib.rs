use palace::{
    AssertRequest, Fact, HistoryEntry, HistoryRequest, InvalidateRequest, Memory, Op, Palace,
    PalaceError, Position, RecallAllRequest, RecallRequest, RevertRequest,
};
use rustler::types::atom::Atom;
use rustler::{Binary, Env, NewBinary, NifMap, Resource, ResourceArc, Term};
#[cfg(feature = "test_support")]
use rustler::Encoder;
use std::panic::AssertUnwindSafe;

// Palace operations are transactional; a NIF panic cannot leave an in-memory store half-updated.
struct PalaceResource(AssertUnwindSafe<Palace>);

#[rustler::resource_impl]
impl Resource for PalaceResource {}

#[derive(NifMap)]
struct ErrorMap {
    code: Atom,
    message: String,
}

fn palace_error_term(env: Env<'_>, error: PalaceError) -> ErrorMap {
    ErrorMap {
        code: Atom::from_str(env, error.code()).expect("Palace error code is an atom name"),
        message: error.to_string(),
    }
}

#[derive(NifMap)]
struct SeqMap {
    seq: u64,
}
#[derive(NifMap)]
struct AssertMap {
    fact_id: u64,
    seq: u64,
}
#[derive(NifMap)]
struct InvalidateMap {
    fact_id: u64,
    at: Vec<i64>,
}
#[derive(NifMap)]
struct RevertMap {
    world: String,
    seq: u64,
}
#[derive(NifMap)]
struct HistoryFilter {
    observer: String,
    subject: String,
}

#[derive(NifMap)]
struct FactMap<'a> {
    id: u64,
    key: Option<String>,
    payload: Binary<'a>,
    valid_from: Vec<i64>,
    valid_to: Option<Vec<i64>>,
}
#[derive(NifMap)]
struct MemoryMap<'a> {
    id: u64,
    subject: String,
    key: Option<String>,
    timeline: String,
    payload: Binary<'a>,
    valid_from: Vec<i64>,
    valid_to: Option<Vec<i64>>,
    previous: Option<u64>,
    earlier: Option<Vec<FactMap<'a>>>,
}
#[derive(NifMap)]
struct RecallMap<'a> {
    world: String,
    observer: String,
    subject: String,
    timeline: String,
    at: Vec<i64>,
    as_of_seq: u64,
    memories: Vec<MemoryMap<'a>>,
}
#[derive(NifMap)]
struct RecallAllMap<'a> {
    world: String,
    observer: String,
    timeline: String,
    at: Vec<i64>,
    as_of_seq: u64,
    memories: Vec<MemoryMap<'a>>,
}
#[derive(NifMap)]
struct HistoryEntryMap<'a> {
    seq: u64,
    op: Atom,
    target_seq: Option<u64>,
    timeline: String,
    observer: String,
    subject: String,
    key: Option<String>,
    at: Vec<i64>,
    payload: Binary<'a>,
    recorded_at: u64,
}
#[derive(NifMap)]
struct HistoryMap<'a> {
    world: String,
    observer: String,
    subject: String,
    as_of_seq: u64,
    entries: Vec<HistoryEntryMap<'a>>,
}
#[derive(NifMap)]
struct ImportMap {
    head_seq: u64,
}

fn bytes<'a>(env: Env<'a>, value: Vec<u8>) -> Binary<'a> {
    NewBinary::from_iter(env, value.into_iter()).into()
}
fn position(value: Position) -> Vec<i64> {
    value.as_slice().to_vec()
}
fn optional_position(value: Option<Position>) -> Option<Vec<i64>> {
    value.map(position)
}

fn fact_map<'a>(env: Env<'a>, fact: Fact) -> FactMap<'a> {
    FactMap {
        id: fact.id,
        key: fact.key,
        payload: bytes(env, fact.payload),
        valid_from: position(fact.valid_from),
        valid_to: optional_position(fact.valid_to),
    }
}
fn memory_map<'a>(env: Env<'a>, memory: Memory) -> MemoryMap<'a> {
    MemoryMap {
        id: memory.id,
        subject: memory.subject,
        key: memory.key,
        timeline: memory.timeline,
        payload: bytes(env, memory.payload),
        valid_from: position(memory.valid_from),
        valid_to: optional_position(memory.valid_to),
        previous: memory.previous,
        earlier: memory
            .earlier
            .map(|facts| facts.into_iter().map(|f| fact_map(env, f)).collect()),
    }
}
fn history_entry_map<'a>(env: Env<'a>, entry: HistoryEntry) -> HistoryEntryMap<'a> {
    let op = match entry.op {
        Op::Assert => "assert",
        Op::Invalidate => "invalidate",
        Op::Revert => "revert",
        // `Op` is non-exhaustive: surface a future variant instead of panicking.
        _ => "unknown",
    };
    HistoryEntryMap {
        seq: entry.seq,
        op: Atom::from_str(env, op).expect("operation atom"),
        target_seq: entry.target_seq,
        timeline: entry.timeline,
        observer: entry.observer,
        subject: entry.subject,
        key: entry.key,
        at: position(entry.at),
        payload: bytes(env, entry.payload),
        recorded_at: entry.recorded_at,
    }
}

#[rustler::nif(schedule = "DirtyIo")]
fn open_sqlite(env: Env<'_>, path: String) -> Result<ResourceArc<PalaceResource>, ErrorMap> {
    Palace::open_sqlite(path)
        .map(|palace| ResourceArc::new(PalaceResource(AssertUnwindSafe(palace))))
        .map_err(|error| palace_error_term(env, error))
}

#[rustler::nif(schedule = "DirtyIo")]
fn open_postgres(env: Env<'_>, url: String) -> Result<ResourceArc<PalaceResource>, ErrorMap> {
    Palace::open_postgres(&url)
        .map(|palace| ResourceArc::new(PalaceResource(AssertUnwindSafe(palace))))
        .map_err(|error| palace_error_term(env, error))
}

#[rustler::nif(name = "assert", schedule = "DirtyIo")]
fn assert_nif(
    env: Env<'_>,
    handle: ResourceArc<PalaceResource>,
    world: String,
    observer: String,
    subject: String,
    key: Option<String>,
    at: Vec<i64>,
    payload: Binary<'_>,
) -> Result<AssertMap, ErrorMap> {
    handle
        .0
        .assert(AssertRequest {
            world,
            observer,
            subject,
            key,
            at: Position::from_vec(at),
            payload: payload.as_slice().to_vec(),
        })
        .map(|result| AssertMap {
            fact_id: result.fact_id,
            seq: result.seq,
        })
        .map_err(|error| palace_error_term(env, error))
}

#[rustler::nif(schedule = "DirtyIo")]
fn invalidate(
    env: Env<'_>,
    handle: ResourceArc<PalaceResource>,
    world: String,
    request: InvalidateMap,
) -> Result<SeqMap, ErrorMap> {
    handle
        .0
        .invalidate(InvalidateRequest {
            world,
            fact_id: request.fact_id,
            at: Position::from_vec(request.at),
        })
        .map(|result| SeqMap { seq: result.seq })
        .map_err(|error| palace_error_term(env, error))
}

#[rustler::nif(schedule = "DirtyIo")]
fn revert(
    env: Env<'_>,
    handle: ResourceArc<PalaceResource>,
    request: RevertMap,
) -> Result<SeqMap, ErrorMap> {
    handle
        .0
        .revert(RevertRequest {
            world: request.world,
            seq: request.seq,
        })
        .map(|result| SeqMap { seq: result.seq })
        .map_err(|error| palace_error_term(env, error))
}

#[rustler::nif(schedule = "DirtyIo")]
fn recall<'a>(
    env: Env<'a>,
    handle: ResourceArc<PalaceResource>,
    world: String,
    observer: String,
    subject: String,
    options: Term<'a>,
) -> Result<RecallMap<'a>, ErrorMap> {
    let at: Vec<i64> = match options
        .map_get(Atom::from_str(env, "at").unwrap())
        .and_then(|value| value.decode())
    {
        Ok(at) => at,
        Err(_) => return Err(palace_error_term(env, PalaceError::InvalidPosition)),
    };
    let with_previous = options
        .map_get(Atom::from_str(env, "with_previous").unwrap())
        .ok()
        .and_then(|value| value.decode().ok())
        .unwrap_or(false);
    let as_of_seq = options
        .map_get(Atom::from_str(env, "as_of_seq").unwrap())
        .ok()
        .and_then(|value| value.decode().ok());
    handle
        .0
        .recall(RecallRequest {
            world,
            observer,
            subject,
            at: Position::from_vec(at),
            with_previous,
            as_of_seq,
        })
        .map(|result| RecallMap {
            world: result.world,
            observer: result.observer,
            subject: result.subject,
            timeline: result.timeline,
            at: position(result.at),
            as_of_seq: result.as_of_seq,
            memories: result
                .memories
                .into_iter()
                .map(|m| memory_map(env, m))
                .collect(),
        })
        .map_err(|error| palace_error_term(env, error))
}

#[rustler::nif(schedule = "DirtyIo")]
fn recall_all<'a>(
    env: Env<'a>,
    handle: ResourceArc<PalaceResource>,
    world: String,
    observer: String,
    options: Term<'a>,
) -> Result<RecallAllMap<'a>, ErrorMap> {
    let at: Vec<i64> = match options
        .map_get(Atom::from_str(env, "at").unwrap())
        .and_then(|value| value.decode())
    {
        Ok(at) => at,
        Err(_) => return Err(palace_error_term(env, PalaceError::InvalidPosition)),
    };
    let as_of_seq = options
        .map_get(Atom::from_str(env, "as_of_seq").unwrap())
        .ok()
        .and_then(|value| value.decode().ok());
    handle
        .0
        .recall_all(RecallAllRequest {
            world,
            observer,
            at: Position::from_vec(at),
            as_of_seq,
        })
        .map(|result| RecallAllMap {
            world: result.world,
            observer: result.observer,
            timeline: result.timeline,
            at: position(result.at),
            as_of_seq: result.as_of_seq,
            memories: result
                .memories
                .into_iter()
                .map(|m| memory_map(env, m))
                .collect(),
        })
        .map_err(|error| palace_error_term(env, error))
}

#[rustler::nif(schedule = "DirtyIo")]
fn history(
    env: Env<'_>,
    handle: ResourceArc<PalaceResource>,
    world: String,
    filter: HistoryFilter,
) -> Result<HistoryMap<'_>, ErrorMap> {
    handle
        .0
        .history(HistoryRequest {
            world,
            observer: filter.observer,
            subject: filter.subject,
        })
        .map(|result| HistoryMap {
            world: result.world,
            observer: result.observer,
            subject: result.subject,
            as_of_seq: result.as_of_seq,
            entries: result
                .entries
                .into_iter()
                .map(|e| history_entry_map(env, e))
                .collect(),
        })
        .map_err(|error| palace_error_term(env, error))
}

#[rustler::nif(schedule = "DirtyIo")]
fn export(env: Env<'_>, handle: ResourceArc<PalaceResource>, world: String) -> Result<Binary<'_>, ErrorMap> {
    // Stub for Task 1: Task 2 replaces this body with `handle.0.export(&world)`.
    let _ = (&handle, &world);
    Err(ErrorMap {
        code: Atom::from_str(env, "not_implemented").expect("not_implemented atom"),
        message: "export not implemented".to_string(),
    })
}

#[rustler::nif(schedule = "DirtyIo")]
fn import(
    env: Env<'_>,
    handle: ResourceArc<PalaceResource>,
    world: String,
    document: Binary<'_>,
) -> Result<ImportMap, ErrorMap> {
    // Stub for Task 1: Task 2 replaces this body with `handle.0.import(&world, document.as_slice())`.
    let _ = (&handle, &world, &document);
    Err(ErrorMap {
        code: Atom::from_str(env, "not_implemented").expect("not_implemented atom"),
        message: "import not implemented".to_string(),
    })
}

#[cfg(feature = "test_support")]
#[rustler::nif(schedule = "DirtyIo")]
fn test_hold_sqlite_lock(env: Env<'_>, path: String, millis: u64) -> Term<'_> {
    let result = (|| {
        let connection =
            rusqlite::Connection::open(path).map_err(|_| PalaceError::StoreUnavailable)?;
        connection
            .execute_batch("BEGIN EXCLUSIVE")
            .map_err(|_| PalaceError::StoreUnavailable)?;
        std::thread::sleep(std::time::Duration::from_millis(millis));
        connection
            .execute_batch("ROLLBACK")
            .map_err(|_| PalaceError::StoreUnavailable)
    })();
    match result {
        Ok(()) => rustler::types::atom::ok().to_term(env),
        Err(error) => (rustler::types::atom::error(), palace_error_term(env, error)).encode(env),
    }
}

rustler::init!("Elixir.Palace.Native");
