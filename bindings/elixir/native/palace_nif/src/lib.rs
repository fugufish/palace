use palace::Palace;
use rustler::{Binary, Resource, ResourceArc, Term};
use std::panic::AssertUnwindSafe;

// Palace operations are transactional; a NIF panic cannot leave an in-memory store half-updated.
struct PalaceResource(AssertUnwindSafe<Palace>);

#[rustler::resource_impl]
impl Resource for PalaceResource {}

#[rustler::nif(schedule = "DirtyIo")]
fn open_sqlite(_path: String) -> Result<ResourceArc<PalaceResource>, String> {
    Err("not implemented".to_owned())
}

#[rustler::nif(schedule = "DirtyIo")]
fn open_postgres(_url: String) -> Result<ResourceArc<PalaceResource>, String> {
    Err("not implemented".to_owned())
}

#[rustler::nif(name = "assert", schedule = "DirtyIo")]
fn assert_nif(
    _handle: ResourceArc<PalaceResource>,
    _world: String,
    _observer: String,
    _subject: String,
    _key: Option<String>,
    _at: Vec<i64>,
    _payload: Binary<'_>,
) -> Result<(), String> {
    Err("not implemented".to_owned())
}

#[rustler::nif(schedule = "DirtyIo")]
fn invalidate(
    _handle: ResourceArc<PalaceResource>,
    _world: String,
    _request: Term<'_>,
) -> Result<(), String> {
    Err("not implemented".to_owned())
}

#[rustler::nif(schedule = "DirtyIo")]
fn revert(_handle: ResourceArc<PalaceResource>, _request: Term<'_>) -> Result<(), String> {
    Err("not implemented".to_owned())
}

#[rustler::nif(schedule = "DirtyIo")]
fn recall(
    _handle: ResourceArc<PalaceResource>,
    _world: String,
    _observer: String,
    _subject: String,
    _options: Term<'_>,
) -> Result<(), String> {
    Err("not implemented".to_owned())
}

#[rustler::nif(schedule = "DirtyIo")]
fn recall_all(
    _handle: ResourceArc<PalaceResource>,
    _world: String,
    _observer: String,
    _options: Term<'_>,
) -> Result<(), String> {
    Err("not implemented".to_owned())
}

#[rustler::nif(schedule = "DirtyIo")]
fn history(
    _handle: ResourceArc<PalaceResource>,
    _world: String,
    _filter: Term<'_>,
) -> Result<(), String> {
    Err("not implemented".to_owned())
}

#[cfg(feature = "test_support")]
#[rustler::nif(schedule = "DirtyIo")]
fn test_hold_sqlite_lock(_path: String, _millis: u64) -> Result<(), String> {
    Err("not implemented".to_owned())
}

rustler::init!("Elixir.Palace.Native");
