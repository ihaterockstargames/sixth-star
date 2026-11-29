//! What waited for submissions, dropped by a thread of its own
//! (`VICTORY_BURY_THREAD=0`: by whoever calls [`super::bury`], as before).
//!
//! After Pokeralho/Skunk's `host/bury_thread.rs` (GPL-3.0), which measured on
//! an 8 GB card that dropping the last reference of host buffers, textures
//! and heaps (calls into the system's video memory manager) took the thread
//! that lands flights 62 to 76 ms of a 91 ms frame, with every wait for
//! flights standing behind it.
//!
//! [`super::bury`] runs on the thread that lands flights and on threads that
//! hold the submission lock. With this, the batch goes to this thread and
//! the caller goes on. Nothing is dropped earlier than before: a batch holds
//! only what [`super::bury_lag`] submissions have finished since. Later, by
//! the thread's own lateness; if the oldest batch waiting is more than
//! [`BEHIND_MOST_US`] old, the caller drops its batch itself, as before, so
//! memory let go is never kept from the card for longer than that.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, OnceLock};

use super::Retired;

type Batch = Vec<(u64, Retired)>;

/// How old the oldest batch waiting may be before callers drop theirs.
const BEHIND_MOST_US: u64 = 500_000;

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_BURY_THREAD").is_none_or(|v| v != "0"))
}

/// Batches given and not dropped yet, each with when it was given.
static QUEUE: Mutex<VecDeque<(u64, Batch)>> = Mutex::new(VecDeque::new());
static MORE: Condvar = Condvar::new();
/// Objects dropped here, and the microseconds that took, since the start.
pub(super) static DROPPED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Whether a batch given at `now` is dropped by its caller: the oldest one
/// waiting was given at `oldest` (`None`: none waits).
fn too_far_behind(oldest: Option<u64>, now: u64) -> bool {
    oldest.is_some_and(|at| now.saturating_sub(at) > BEHIND_MOST_US)
}

/// Takes `done` to be dropped by the thread; gives it back if there is no
/// thread or it is too far behind.
pub(super) fn give(done: Batch) -> Option<Batch> {
    static STARTED: OnceLock<bool> = OnceLock::new();
    if !on() {
        return Some(done);
    }
    let started = *STARTED.get_or_init(|| {
        let made = std::thread::Builder::new().name("victory-bury".into()).spawn(worker);
        match &made {
            Ok(_) => tracing::info!("objects that waited for submissions are dropped by a thread of their own (VICTORY_BURY_THREAD=0: by their callers)"),
            Err(e) => tracing::warn!(error = %e, "no thread to drop objects: dropped by their callers"),
        }
        made.is_ok()
    });
    if !started {
        return Some(done);
    }
    let now = super::now_us().max(1);
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if too_far_behind(queue.front().map(|(at, _)| *at), now) {
        return Some(done);
    }
    queue.push_back((now, done));
    drop(queue);
    MORE.notify_one();
    None
}

fn worker() {
    loop {
        let (_, batch) = {
            let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(next) = queue.pop_front() {
                    break next;
                }
                queue = MORE.wait(queue).unwrap_or_else(|e| e.into_inner());
            }
        };
        let began = std::time::Instant::now();
        let n = batch.len() as u64;
        drop(batch);
        DROPPED[0].fetch_add(n, Relaxed);
        DROPPED[1].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
    }
}

#[cfg(test)]
#[test]
fn callers_drop_their_batch_when_the_thread_is_far_behind() {
    assert!(!too_far_behind(None, 10_000_000));
    assert!(!too_far_behind(Some(9_600_000), 10_000_000));
    assert!(too_far_behind(Some(9_400_000), 10_000_000));
}
