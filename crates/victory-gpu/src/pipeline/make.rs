//! Host pipelines are made by workers, not by the title thread that first
//! records a draw with them. Translating a shader and the host driver's
//! compile take from milliseconds to seconds each (structurisation of the
//! biggest compute programs ~0.4 s, some driver compiles 3.4 s), and
//! the title's first world frame wants over 1,200 new pipelines: made
//! on its recording threads, that frame took more than 30 s and the
//! title's GPU watchdog ended the run (decision 0007, "Pipelines made off
//! the title's threads").
//!
//! A first use queues the pipeline and waits for it within a budget per
//! frame, so the cheap ones (menus, one-off passes such as a colour-grading
//! bake) are there at once as before; past the budget a draw or dispatch
//! whose pipeline is not ready is dropped, as an untranslated one is.
//!
//! The default budget is half a second per title frame. A pass the title
//! runs only once and whose pipeline takes longer is lost. Passes over the
//! screen (no vertex input, no depth) have workers and a longer budget of
//! their own ([`screen_budget`]): the title fills its lighting tables with
//! such draws once, at the world's first frame, and behind a world's worth of
//! pipelines they were dropped; that run had no lamps and no diffuse light to
//! its end (run textures-d2, the first after a new translation; Belobug
//! 18e57db8 found the same).

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::Shader;
use super::host::{GraphicsState, HostPipeline};

/// What a host pipeline is made from, and the host pipeline once made.
pub(crate) struct Pending {
    shaders: Vec<Arc<Shader>>,
    pub(crate) graphics: Option<Box<GraphicsState>>,
    queue_state: AtomicU8,
    /// Taken by a worker from [`Queue::slow`].
    was_slow: AtomicBool,
    made: OnceLock<Option<HostPipeline>>,
    /// What identifies it across runs (shader containers and state), and
    /// whether a draw or dispatch has requested it yet.
    key: String,
    used: AtomicBool,
    /// A pass over the screen ([`GraphicsState::screen_pass`]) or a confirmed
    /// opening-scene / bake producer that must never sit behind cold RT shaders.
    screen: bool,
    /// Confirmed first-scene / bake producer prepared early even on a cold cache.
    scene_input: bool,
    /// Why this pipeline is intentionally skipped (named in `VICTORY_LEAVE_OUT`).
    left_out: Option<&'static str>,
    /// The last title frame a draw asked for it and found it not made
    /// ([`newest`]).
    asked_frame: AtomicU64,
    /// Its entry in [`LIVE`], if it was made by [`shared`].
    shared_as: Option<Identity>,
}

/// What makes two title pipelines one host pipeline: the same containers
/// (shared by full content hash, so the same `Arc`) in the same stages and
/// the same graphics state ([`GraphicsState::describe`], every field of it).
/// Exact, unlike the 128-bit [`Pending::key`].
#[derive(Clone, PartialEq, Eq, Hash)]
struct Identity {
    shaders: Vec<(&'static str, usize)>,
    graphics: Option<String>,
}

impl Identity {
    fn of(shaders: &[Arc<Shader>], graphics: Option<&GraphicsState>) -> Identity {
        Identity {
            shaders: shaders.iter().map(|s| (s.stage, Arc::as_ptr(s) as usize)).collect(),
            graphics: graphics.map(GraphicsState::describe),
        }
    }
}

/// Every [`Pending`] alive that [`shared`] made, by identity. An entry lives
/// as long as its pending pipeline (whose `Drop` removes it), so the map is
/// no larger than the distinct pipelines alive, and the containers an
/// identity points at are kept alive by that pipeline.
static LIVE: Mutex<Option<std::collections::HashMap<Identity, std::sync::Weak<Pending>>>> = Mutex::new(None);

/// The pending host pipeline for these shaders and this state: the one alive
/// for an identical title pipeline if there is one, so that two creations of
/// one pipeline state are made (translated, compiled, queued, waited for)
/// once. A new one otherwise.
pub(crate) fn shared(shaders: Vec<Arc<Shader>>, graphics: Option<Box<GraphicsState>>) -> Arc<Pending> {
    let identity = Identity::of(&shaders, graphics.as_deref());
    let alive = |live: &Option<std::collections::HashMap<Identity, std::sync::Weak<Pending>>>| {
        live.as_ref().and_then(|m| m.get(&identity)).and_then(std::sync::Weak::upgrade)
    };
    if let Some(p) = alive(&LIVE.lock().unwrap_or_else(|e| e.into_inner())) {
        return p;
    }
    // Made without the lock (it scans the containers); another thread may
    // have made the same meanwhile.
    let mut fresh = Pending::new(shaders, graphics);
    fresh.shared_as = Some(identity.clone());
    let fresh = Arc::new(fresh);
    let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = alive(&live) {
        drop(live);
        // (Ours is dropped here, without the lock its `Drop` takes.)
        return p;
    }
    live.get_or_insert_with(Default::default).insert(identity, Arc::downgrade(&fresh));
    fresh
}

impl Drop for Pending {
    fn drop(&mut self) {
        let Some(identity) = &self.shared_as else { return };
        let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(map) = live.as_mut() else { return };
        // Only our own entry: a pipeline made for the same identity after
        // our last reference went may stand there already.
        if map.get(identity).is_some_and(|w| std::ptr::eq(w.as_ptr(), self)) {
            map.remove(identity);
        }
    }
}

/// Shader hashes whose pipelines are left out in every build
/// (`VICTORY_LEAVE_OUT=<16 hex digits>[,..]`; none by default;
/// `VICTORY_SKIP_PIPELINES` does the same in diagnostics builds only). A
/// program that waits for other waves by spinning can take several
/// milliseconds of the card a frame on a host of 32-lane waves.
fn leave_out() -> &'static [String] {
    static HASHES: OnceLock<Vec<String>> = OnceLock::new();
    HASHES.get_or_init(|| {
        std::env::var("VICTORY_LEAVE_OUT")
            .unwrap_or_default()
            .split(',')
            .map(|h| h.trim().to_ascii_lowercase())
            .filter(|h| h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit()))
            .collect()
    })
}

/// Names whose compute programs are left out in every build
/// (`VICTORY_LEAVE_OUT_NAMED=<name>[,..]`: a program whose container holds one
/// of them; none by default), with the structure builder off
/// (`VICTORY_BVH_BUILDER` not `1`): passes that only shade or trace against
/// ray-tracing structures, which then hold nothing, and clog the compiler
/// queue on a cold start. Which names those are is knowledge of one title,
/// kept in local settings.
fn leave_out_named() -> &'static [String] {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        if std::env::var_os("VICTORY_BVH_BUILDER").is_some_and(|v| v == "1") {
            return Vec::new();
        }
        names_in(&std::env::var("VICTORY_LEAVE_OUT_NAMED").unwrap_or_default())
    })
}

/// The names in a comma-separated list.
fn names_in(value: &str) -> Vec<String> {
    value.split(',').map(str::trim).filter(|n| !n.is_empty()).map(str::to_owned).collect()
}

/// Whether a compute stage of `shaders` names one of `names` in its container.
fn named(shaders: &[Arc<Shader>], names: &[String]) -> bool {
    shaders.iter().any(|s| {
        s.stage == "compute" && names.iter().any(|n| s.container.windows(n.len()).any(|w| w == n.as_bytes()))
    })
}

fn left_out(shaders: &[Arc<Shader>]) -> Option<&'static str> {
    if !leave_out().is_empty() && shaders.iter().any(|s| leave_out().contains(&s.hash)) {
        return Some("named in VICTORY_LEAVE_OUT, left out");
    }
    if named(shaders, leave_out_named()) {
        return Some("named in VICTORY_LEAVE_OUT_NAMED without the structure builder, left out");
    }
    None
}

/// First-scene producers (`VICTORY_SCENE_INPUT_SHADERS`, log hashes, and
/// the bake programs, `VICTORY_BAKE_PIXEL_SHADERS`; none by default): made
/// at creation even on a cold launch, so that a pass a title dispatches once
/// (a map it builds at the start, a bake) never misses its first frame. A
/// dispatch dropped while its pipeline was still being made leaves what it
/// builds missing for the run. Which programs they are is knowledge of one
/// title, kept in local settings.
fn scene_input(shaders: &[Arc<Shader>]) -> bool {
    shaders.iter().any(|s| {
        crate::hash_list!("VICTORY_SCENE_INPUT_SHADERS").contains(&s.hash) || crate::draw::bake_pixel_shaders().contains(&s.hash)
    })
}

// SAFETY: D3D12 objects are free-threaded; the graphics state (whose input
// elements point into its own names) is only read after creation.
unsafe impl Send for Pending {}
// SAFETY: as above.
unsafe impl Sync for Pending {}

impl Pending {
    pub(crate) fn new(shaders: Vec<Arc<Shader>>, graphics: Option<Box<GraphicsState>>) -> Pending {
        let mut key = blake3::Hasher::new();
        for s in &shaders {
            key.update(s.stage.as_bytes());
            key.update(s.hash.as_bytes());
        }
        key.update(graphics.as_ref().map(|g| g.describe()).unwrap_or_default().as_bytes());
        let scene_input = scene_input(&shaders);
        let screen = (graphics.as_ref().is_some_and(|g| g.screen_pass())
            && shaders.iter().all(|s| s.stage != "mesh"))
            || scene_input;
        let left_out = left_out(&shaders);
        Pending {
            screen,
            scene_input,
            left_out,
            shaders,
            graphics,
            queue_state: AtomicU8::new(NOT_QUEUED),
            was_slow: AtomicBool::new(false),
            asked_frame: AtomicU64::new(0),
            made: OnceLock::new(),
            key: key.finalize().to_hex()[..32].to_owned(),
            used: AtomicBool::new(false),
            shared_as: None,
        }
    }

    pub(super) fn key(&self) -> &str {
        &self.key
    }

    fn make(&self) {
        self.make_with(|| {
            let began = Instant::now();
            let made = HostPipeline::new(&self.shaders, self.graphics.as_deref());
            super::library::note_time(&self.key, began.elapsed().as_millis() as u64);
            made
        });
    }

    fn make_with(&self, build: impl FnOnce() -> Option<HostPipeline>) {
        self.made.get_or_init(|| {
            // A failed translation must complete this queue entry and wake its waiters:
            // a panic left `made` empty for ever and the worker thread gone with it.
            match catch_unwind(AssertUnwindSafe(build)) {
                Ok(pipeline) => pipeline,
                Err(_) => {
                    tracing::warn!(shaders = ?self.shaders, "host pipeline build panicked");
                    None
                }
            }
        });
        let (lock, done) = &DONE;
        let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
        done.notify_all();
    }
}

/// Why a pipeline has no host pipeline (diagnostics): left out on purpose
/// ([`left_out`]), its shaders that do not translate, else "refused" or
/// "being made"; `None` if it has one. (A pipeline left out is never made:
/// it was counted as "being made" in every frame, some 630 indirect
/// ray-tracing resolves a frame in gameplay, while no pipeline was queued.)
#[cfg(feature = "diagnostics")]
pub(crate) fn missing(p: &Pending) -> Option<String> {
    if let Some(why) = p.left_out {
        return Some(format!("left out on purpose: {why}"));
    }
    match p.made.get() {
        Some(Some(_)) => None,
        None => Some("being made".into()),
        Some(None) => {
            let failed: Vec<String> = p
                .shaders
                .iter()
                .filter(|s| matches!(s.translated.get(), Some(None)))
                .map(|s| format!("{} {}", s.stage, s.hash))
                .collect();
            Some(if failed.is_empty() {
                format!("refused {:?}", p.shaders)
            } else {
                failed.join(" + ")
            })
        }
    }
}

/// The hashes of the shaders `p` is made of.
pub(crate) fn hashes(p: &Pending) -> String {
    let hashes: Vec<&str> = p.shaders.iter().map(|s| s.hash.as_str()).collect();
    hashes.join("+")
}

/// Signalled whenever a worker has made a pipeline.
static DONE: (Mutex<()>, Condvar) = (Mutex::new(()), Condvar::new());

/// Waiting allowed per title frame, over all threads.
fn wait_budget() -> Duration {
    static BUDGET: OnceLock<Duration> = OnceLock::new();
    *BUDGET.get_or_init(|| {
        let millis = std::env::var("VICTORY_PIPELINE_WAIT_MS")
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(500);
        tracing::info!(millis, "host pipeline wait budget per frame");
        Duration::from_millis(millis)
    })
}

/// As [`wait_budget`], for passes over the screen (`VICTORY_SCREEN_WAIT_MS`,
/// 10 s; 0: like the others). Below the title's 30 s watchdog.
fn screen_budget() -> Duration {
    static BUDGET: OnceLock<Duration> = OnceLock::new();
    *BUDGET.get_or_init(|| {
        let millis = std::env::var("VICTORY_SCREEN_WAIT_MS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(10_000);
        Duration::from_millis(millis)
    })
}

/// Whether passes over the screen go before the others.
fn screens_first() -> bool {
    !screen_budget().is_zero()
}

/// Pipelines queued and not made yet.
static WAITING: AtomicU64 = AtomicU64::new(0);

/// Draws and dispatches (direct and indirect) asked of a pipeline left out on
/// purpose ([`left_out`]), since the last [`take_left_out`].
static LEFT_OUT: AtomicU64 = AtomicU64::new(0);

/// See [`LEFT_OUT`] (for the frame line).
pub(crate) fn take_left_out() -> u64 {
    LEFT_OUT.swap(0, Ordering::Relaxed)
}

/// Pipelines queued and not made yet (for the frame line).
pub(crate) fn waiting() -> u64 {
    WAITING.load(Ordering::Relaxed)
}

/// The host pipeline if it is made (or is made within the frame's budget);
/// queues it on first use.
pub(crate) fn ready(p: &Arc<Pending>) -> Option<&HostPipeline> {
    if p.left_out.is_some() {
        LEFT_OUT.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    // A still-pending pipeline was requested by the title too. Prewarm it
    // on the next launch, even if this run never got to use it.
    if !p.used.load(Ordering::Relaxed) && !p.used.swap(true, Ordering::Relaxed) {
        super::library::note_used(&p.key);
    }
    if p.made.get().is_none() {
        let frame = crate::frame::current();
        p.asked_frame.store(frame, Ordering::Relaxed);
        start(p, REQUESTED);
        if p.graphics.is_none() && compute_waits() {
            // Made here, or waited for while a worker makes it.
            p.make();
        } else {
            wait(p, crate::frame::current());
        }
    }
    p.made.get()?.as_ref()
}

/// Whether a dispatch waits for its compute pipeline until it is made,
/// whatever the frame's budget ([`wait_budget`]); a draw still waits within
/// the budget and is dropped while its pipeline is not there.
///
/// A dropped draw is drawn again in the next frame. A dropped dispatch may
/// not be: the title runs some compute passes once, when a scene changes
/// (a buffer reset or cleared), and what they leave is read for as long as
/// the scene lasts. In the prison corridor a compute program met for the
/// first time took 4.4 s to make on a 16 GB machine; its one dispatch was
/// dropped after the half second of budget, and the windows of the room
/// before stayed blended over the whole picture for minutes (run 195).
/// A wait of seconds once (the pipeline library has it on the next run)
/// against a picture wrong until the scene ends.
/// On by default; `VICTORY_PIPELINE_COMPUTE_WAIT=0`: within the budget, as
/// before.
fn compute_waits() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_PIPELINE_COMPUTE_WAIT").is_none_or(|v| v != "0"))
}

/// Makes `p` on this thread if it is not made yet (waiting for a worker
/// that is making it); whether it has a host pipeline.
pub(crate) fn now(p: &Arc<Pending>) -> bool {
    if p.left_out.is_some() {
        return false;
    }
    p.make();
    p.made.get().is_some_and(|made| made.is_some())
}

/// At the title's creation of a pipeline: starts it at once if an earlier
/// run drew with it (during loading, so the world's first frames find it),
/// or if it is a confirmed opening-scene / bake producer.
pub(crate) fn early(p: &Arc<Pending>) {
    if p.left_out.is_some() {
        return;
    }
    if !p.shaders.is_empty() && (p.scene_input || super::library::wanted_early(&p.key)) {
        super::library::EARLY.fetch_add(1, Ordering::Relaxed);
        start(p, if p.scene_input { REQUESTED } else { EARLY });
    }
}

/// Whether the frame's budget is one for all threads together: a thread
/// that waits takes what is left of it and gives back what it did not
/// use. Counted only when a wait had ended, the budget was one per thread:
/// each of the title's five recording threads began its first wait of a
/// frame with nothing counted yet and waited the whole half second, 2.5 s
/// of waiting in every frame in which pipelines were being made (runs
/// 34-49: "2504 ms waiting for pipelines" in each such frame).
/// On by default; `VICTORY_PIPELINE_WAIT_SHARED=0` counts as before.
fn shared_budget() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_PIPELINE_WAIT_SHARED").is_none_or(|v| v != "0"))
}

/// Waits for `p` while frame `frame` has budget left.
fn wait(p: &Pending, frame: u64) {
    let screen = p.screen && screens_first();
    let budget = if screen { screen_budget() } else { wait_budget() };
    if budget.is_zero() {
        return;
    }
    // The frame the budget belongs to, and what was waited of it (or is
    // taken by a thread waiting now); of the passes over the screen too.
    static SPENT: [Mutex<(u64, Duration)>; 2] = [const { Mutex::new((u64::MAX, Duration::ZERO)) }; 2];
    let spent_of = &SPENT[usize::from(screen)];
    let shared = shared_budget();
    let left = {
        let mut spent = spent_of.lock().unwrap_or_else(|e| e.into_inner());
        if spent.0 != frame {
            *spent = (frame, Duration::ZERO);
        }
        let left = budget.saturating_sub(spent.1);
        if shared {
            spent.1 += left;
        }
        left
    };
    if left.is_zero() {
        return;
    }
    let started = Instant::now();
    let (lock, done) = &DONE;
    let mut held = lock.lock().unwrap_or_else(|e| e.into_inner());
    while p.made.get().is_none() {
        let rest = left.saturating_sub(started.elapsed());
        if rest.is_zero() {
            break;
        }
        held = done.wait_timeout(held, rest).unwrap_or_else(|e| e.into_inner()).0;
    }
    drop(held);
    let waited = started.elapsed().min(left);
    if screen && waited > Duration::from_millis(500) {
        tracing::info!(
            ms = waited.as_millis() as u64,
            made = p.made.get().is_some(),
            shaders = ?p.shaders,
            "a pass over the screen was waited for (VICTORY_SCREEN_WAIT_MS=0: dropped past half a second a frame)"
        );
    }
    {
        let mut spent = spent_of.lock().unwrap_or_else(|e| e.into_inner());
        // A frame that began meanwhile has its own budget.
        if spent.0 == frame {
            if shared {
                spent.1 = spent.1.saturating_sub(left - waited);
            } else {
                spent.1 += waited;
            }
        }
    }
    #[cfg(feature = "diagnostics")]
    crate::copystat::add(
        crate::copystat::C::PipelineWaitUs,
        started.elapsed().as_micros() as u64,
    );
}

const NOT_QUEUED: u8 = 0;
const EARLY: u8 = 1;
const REQUESTED: u8 = 2;
const MAKING: u8 = 3;

/// How many workers may make pipelines at once that are known to take long
/// and that no draw has asked for: a quarter of them. On a fresh cache (a
/// change of the translator or the driver) the early list begins with
/// programs that take tens of seconds each: all 16 workers were in them
/// through the whole of the title's loading, 97 pipelines made in 20 s, and
/// the first minute and a half of the world ran at 0.5 to 1.6 s a frame,
/// dropping up to 2,900 draws a frame (run shaders-1).
/// `VICTORY_PIPELINE_SLOW=0`: in the order the title creates them, as before.
fn slow_limit() -> usize {
    static LIMIT: OnceLock<usize> = OnceLock::new();
    *LIMIT.get_or_init(|| {
        if std::env::var_os("VICTORY_PIPELINE_SLOW").is_some_and(|v| v == "0") {
            usize::MAX
        } else {
            (worker_count(None, std::thread::available_parallelism().map_or(2, |n| n.get())) / 4).max(1)
        }
    })
}

struct Queue {
    /// Requested passes over the screen: before all others, and the only ones
    /// [`SCREEN_WORKERS`] take.
    screen: VecDeque<Arc<Pending>>,
    early: VecDeque<Arc<Pending>>,
    /// Those of the early ones known to take long, and how many of them are
    /// being made ([`slow_limit`]).
    slow: VecDeque<Arc<Pending>>,
    slow_now: usize,
    requested: VecDeque<Arc<Pending>>,
}

impl Queue {
    const fn new() -> Self {
        Self {
            screen: VecDeque::new(),
            early: VecDeque::new(),
            slow: VecDeque::new(),
            slow_now: 0,
            requested: VecDeque::new(),
        }
    }

    /// Queues an unrequested pipeline or promotes one queued at creation.
    /// Returns whether it is new to the queue, or `None` if nothing changed.
    fn push(&mut self, p: &Arc<Pending>, priority: u8) -> Option<bool> {
        self.push_as(p, priority, slow_limit() != usize::MAX && super::library::slow(&p.key))
    }

    fn push_as(&mut self, p: &Arc<Pending>, priority: u8, slow: bool) -> Option<bool> {
        let prev = p.queue_state.load(Ordering::Relaxed);
        if prev >= priority {
            return None;
        }
        p.queue_state.store(priority, Ordering::Relaxed);
        if priority == REQUESTED && p.screen && screens_first() {
            self.screen.push_back(p.clone());
        } else if priority == REQUESTED {
            self.requested.push_back(p.clone());
        } else if slow {
            self.slow.push_back(p.clone());
        } else {
            self.early.push_back(p.clone());
        }
        Some(prev == NOT_QUEUED)
    }

    fn pop(&mut self, screens_only: bool, slow_limit: usize) -> Option<Arc<Pending>> {
        // An early entry can have been promoted and claimed already.
        let unclaimed = |list: &mut VecDeque<Arc<Pending>>| {
            std::iter::from_fn(|| list.pop_front()).find(|p| p.queue_state.load(Ordering::Relaxed) == EARLY)
        };
        let mut p = self.screen.pop_front();
        if p.is_none() && !screens_only {
            p = newest(&mut self.requested).or_else(|| unclaimed(&mut self.early));
            if p.is_none() && self.slow_now < slow_limit {
                p = unclaimed(&mut self.slow);
                if let Some(p) = &p {
                    p.was_slow.store(true, Ordering::Relaxed);
                    self.slow_now += 1;
                }
            }
        }
        let p = p?;
        p.queue_state.store(MAKING, Ordering::Relaxed);
        Some(p)
    }
}

/// `VICTORY_PIPELINE_NOW_FIRST=1`: of the requested pipelines, the first
/// one a draw of this frame or the one before asked for, else the oldest.
/// In the order asked alone, a cold library had the world's requests waiting
/// 10 to 175 s behind requests of scenes the title had already left, and the
/// frame on screen got none of its own until those were made. Off: in the
/// order asked, as before.
fn now_first() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_PIPELINE_NOW_FIRST").is_some_and(|v| v == "1"))
}

fn newest(list: &mut VecDeque<Arc<Pending>>) -> Option<Arc<Pending>> {
    if !now_first() {
        return list.pop_front();
    }
    let since = crate::frame::current().saturating_sub(1);
    let at = list.iter().position(|p| p.asked_frame.load(Ordering::Relaxed) >= since);
    match at {
        Some(at) => list.remove(at),
        None => list.pop_front(),
    }
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue::new());
static AVAILABLE: Condvar = Condvar::new();

/// Start or promote work for a draw without waiting behind the entire early
/// list. Queue changes and worker claims happen under the same lock.
fn start(p: &Arc<Pending>, priority: u8) {
    if p.queue_state.load(Ordering::Relaxed) >= priority {
        return;
    }
    if !workers() {
        if p.queue_state.swap(MAKING, Ordering::Relaxed) == NOT_QUEUED {
            p.make();
        }
        return;
    }
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(new) = queue.push(p, priority) {
        if new {
            PEAK.fetch_max(WAITING.fetch_add(1, Ordering::Relaxed) + 1, Ordering::Relaxed);
        }
        // (One woken could be a worker that takes passes over the screen
        // alone: it would leave the pipeline to nobody.)
        AVAILABLE.notify_all();
    }
}

/// Workers that make passes over the screen alone, besides the others.
const SCREEN_WORKERS: usize = 2;

fn next(screens_only: bool) -> Arc<Pending> {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if let Some(p) = queue.pop(screens_only, slow_limit()) {
            return p;
        }
        queue = AVAILABLE.wait(queue).unwrap_or_else(|e| e.into_inner());
    }
}

/// How many workers make pipelines: `asked` (`VICTORY_PIPELINE_WORKERS`, 1 to
/// 64), else two thirds of the logical processors, 2 to 16. They run below the
/// title's own threads, and a cold cache queues hundreds at once.
fn worker_count(asked: Option<usize>, processors: usize) -> usize {
    worker_count_for(asked, processors, false)
}

fn worker_count_for(asked: Option<usize>, processors: usize, limited_ram: bool) -> usize {
    match asked {
        Some(n) => n.clamp(1, 64),
        None if limited_ram => (processors * 3 / 4).clamp(2, 8),
        None => (processors * 2 / 3).clamp(2, 16),
    }
}

/// Starts the workers ([`worker_count`]) on first use.
fn workers() -> bool {
    static RUNNING: OnceLock<bool> = OnceLock::new();
    *RUNNING.get_or_init(|| {
        let mut running = false;
        let workers = worker_count_for(
            std::env::var("VICTORY_PIPELINE_WORKERS")
                .ok()
                .and_then(|v| v.trim().parse().ok()),
            std::thread::available_parallelism().map_or(2, |n| n.get()),
            crate::residency::limited_host_ram(),
        );
        tracing::info!(workers, "pipeline workers");
        let screens = if screens_first() { SCREEN_WORKERS } else { 0 };
        for i in 0..workers + screens {
            let screens_only = i >= workers;
            let spawned = std::thread::Builder::new()
                .name(format!("victory-pipelines-{i}"))
                .spawn(move || {
                    // Below the title's own threads (loading, recording),
                    // and the streaming one, which is below normal itself
                    // (`VICTORY_PIPELINE_LOWEST=0`: level with it, as before).
                    let lowest = !screens_only && std::env::var_os("VICTORY_PIPELINE_LOWEST").is_none_or(|v| v != "0");
                    if !screens_only {
                        crate::cores::keep_off_the_frames_cores("victory-pipelines");
                    }
                    // SAFETY: a plain call on our own thread.
                    unsafe {
                        use windows::Win32::System::Threading::*;
                        let priority = if lowest { THREAD_PRIORITY_LOWEST } else { THREAD_PRIORITY_BELOW_NORMAL };
                        let _ = SetThreadPriority(GetCurrentThread(), priority);
                    }
                    loop {
                        let p = next(screens_only);
                        let _turn = CommitGate::enter();
                        p.make();
                        if p.was_slow.load(Ordering::Relaxed) {
                            let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
                            queue.slow_now -= 1;
                            AVAILABLE.notify_all();
                        }
                        if WAITING.fetch_sub(1, Ordering::Relaxed) == 1 {
                            drained();
                        } else {
                            super::library::save_while_busy();
                        }
                    }
                });
            if let Err(e) = spawned {
                tracing::warn!(error = %e, "no pipeline worker");
            } else {
                running = true;
            }
        }
        running
    })
}

/// How many pipeline workers may run the driver's compiler at once for the
/// system's commit left (bytes): every worker above 6 GiB, two from there,
/// one under 3 GiB. Each compile holds the driver's compiler memory; on a
/// PC with 32 GB of RAM and an 8 GB card, a dozen of them at once while a
/// title loads its first scene took the system's commit to its limit and
/// the title's next allocation failed (access violation, 4 GB of commit
/// left at the last memory line). `VICTORY_PIPELINE_COMMIT_GATE=0`: none.
fn compiles_allowed(commit_left: u64) -> usize {
    const GIB: u64 = 1 << 30;
    match commit_left {
        n if n >= 6 * GIB => usize::MAX,
        n if n >= 3 * GIB => 2,
        _ => 1,
    }
}

/// The system's commit left (bytes), `None` if Windows does not say.
#[cfg(windows)]
fn commit_left() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: plain data; zero is a valid value.
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: a plain query into our own struct.
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then_some(status.ullAvailPageFile)
}

/// A worker's turn at the compiler while commit is short ([`compiles_allowed`]).
struct CommitGate;

/// Compiles running now, and those that waited for commit since the start.
static COMPILING: AtomicU64 = AtomicU64::new(0);
static COMMIT_WAITS: AtomicU64 = AtomicU64::new(0);

impl CommitGate {
    fn enter() -> CommitGate {
        static ON: OnceLock<bool> = OnceLock::new();
        if *ON.get_or_init(|| std::env::var_os("VICTORY_PIPELINE_COMMIT_GATE").is_none_or(|v| v != "0")) {
            let mut waited = false;
            loop {
                let allowed = commit_left().map_or(usize::MAX, compiles_allowed) as u64;
                let now = COMPILING.load(Ordering::Acquire);
                if now < allowed
                    && COMPILING.compare_exchange(now, now + 1, Ordering::AcqRel, Ordering::Acquire).is_ok()
                {
                    break;
                }
                if !waited {
                    waited = true;
                    if COMMIT_WAITS.fetch_add(1, Ordering::Relaxed).is_power_of_two() {
                        tracing::warn!(
                            commit_left_mib = commit_left().unwrap_or(0) >> 20,
                            allowed,
                            "pipeline workers held back: the system's commit is short (VICTORY_PIPELINE_COMMIT_GATE=0 turns it off)"
                        );
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        } else {
            COMPILING.fetch_add(1, Ordering::AcqRel);
        }
        CommitGate
    }
}

impl Drop for CommitGate {
    fn drop(&mut self) {
        COMPILING.fetch_sub(1, Ordering::AcqRel);
    }
}

/// The most pipelines waiting at once since the workers last ran out.
static PEAK: AtomicU64 = AtomicU64::new(0);

/// The workers ran out of work: logged after a batch of 10 or more, and
/// the cache saved (at most every 20 s).
fn drained() {
    use super::library::{EARLY, LOADED, MADE};
    if PEAK.swap(0, Ordering::Relaxed) >= 10 {
        tracing::info!(
            made = MADE.load(Ordering::Relaxed),
            loaded = LOADED.load(Ordering::Relaxed),
            started_early = EARLY.load(Ordering::Relaxed),
            "host pipelines all made"
        );
    }
    super::library::save(false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_are_held_back_when_commit_is_short() {
        const GIB: u64 = 1 << 30;
        assert_eq!(compiles_allowed(16 * GIB), usize::MAX);
        assert_eq!(compiles_allowed(6 * GIB), usize::MAX);
        assert_eq!(compiles_allowed(4 * GIB), 2);
        assert_eq!(compiles_allowed(3 * GIB), 2);
        assert_eq!(compiles_allowed(2 * GIB), 1);
        assert_eq!(compiles_allowed(0), 1);
    }

    #[test]
    fn worker_count_follows_the_processors_and_the_switch() {
        assert_eq!(worker_count(None, 1), 2);
        assert_eq!(worker_count(None, 24), 16);
        assert_eq!(worker_count(None, 64), 16);
        assert_eq!(worker_count(Some(0), 24), 1);
        assert_eq!(worker_count(Some(20), 24), 20);
        assert_eq!(worker_count_for(None, 8, true), 6);
        assert_eq!(worker_count_for(None, 16, true), 8);
        assert_eq!(worker_count_for(None, 24, true), 8);
        assert_eq!(worker_count_for(Some(12), 8, true), 12);
    }

    /// A first use queues the pipeline and, within the budget, gets the
    /// worker's answer (here: no host pipeline for no shaders).
    #[test]
    fn first_use_is_made_by_a_worker() {
        let p = Arc::new(Pending::new(Vec::new(), None));
        assert!(ready(&p).is_none());
        assert_ne!(p.queue_state.load(Ordering::Relaxed), NOT_QUEUED);
        let started = Instant::now();
        while p.made.get().is_none() && started.elapsed() < Duration::from_secs(10) {
            std::thread::yield_now();
        }
        assert!(matches!(p.made.get(), Some(None)));
    }

    /// A panic inside a build must not take the worker thread with it, nor
    /// leave the queue entry open for ever.
    #[test]
    fn a_panicking_pipeline_is_refused_and_the_worker_continues() {
        let bad = Arc::new(Pending::new(Vec::new(), None));
        let good = Arc::new(Pending::new(Vec::new(), None));
        let failed = bad.clone();
        let next = good.clone();
        let worker = std::thread::spawn(move || {
            failed.make_with(|| panic!("synthetic pipeline build panic"));
            next.make_with(|| None);
        });

        worker.join().expect("the pipeline worker should survive");
        assert!(matches!(bad.made.get(), Some(None)));
        assert!(matches!(good.made.get(), Some(None)));

        bad.make_with(|| panic!("the refused pipeline should stay complete"));
        assert!(matches!(bad.made.get(), Some(None)));
    }

    /// A pipeline left out on purpose (`VICTORY_LEAVE_OUT`) is never queued, so never made:
    /// it is counted as left out, and named so, not as "being made" (some 630 indirect
    /// dispatches a frame were, in every gameplay frame).
    #[test]
    fn pipelines_left_out_are_counted_and_never_queued() {
        let mut p = Pending::new(Vec::new(), None);
        p.left_out = Some("named in VICTORY_LEAVE_OUT, left out");
        let p = Arc::new(p);
        let before = LEFT_OUT.load(Ordering::Relaxed);
        assert!(ready(&p).is_none());
        assert!(ready(&p).is_none());
        assert!(!now(&p));
        assert_eq!(p.queue_state.load(Ordering::Relaxed), NOT_QUEUED);
        assert!(p.made.get().is_none());
        assert!(LEFT_OUT.load(Ordering::Relaxed) >= before + 2);
        #[cfg(feature = "diagnostics")]
        assert_eq!(
            missing(&p).as_deref(),
            Some("left out on purpose: named in VICTORY_LEAVE_OUT, left out")
        );
    }

    /// A name list leaves out the compute programs that hold one of its names, only those.
    #[test]
    fn named_programs_are_found_in_their_compute_containers() {
        let shader = |stage: &'static str, name: &[u8]| {
            Arc::new(Shader {
                stage,
                hash: "1122334455667788".to_owned(),
                container: name.to_vec(),
                #[cfg(windows)]
                translated: OnceLock::new(),
            })
        };
        let names = names_in(" CS_Example , ,Other");
        assert_eq!(names, ["CS_Example", "Other"]);
        assert!(named(&[shader("compute", b"..\0CS_Example_1\0..")], &names));
        assert!(!named(&[shader("vertex", b"..CS_Example..")], &names));
        assert!(!named(&[shader("compute", b"..CS_Exampl..")], &names));
        assert!(!named(&[shader("compute", b"..CS_Example..")], &[]));
    }

    /// A program not named as a first-scene producer (none are by default)
    /// waits for its first use, with the ordinary budget.
    #[test]
    fn only_named_programs_are_made_at_creation() {
        let shader = |hash: &str| {
            Arc::new(Shader {
                stage: "compute",
                hash: hash.to_owned(),
                container: Vec::new(),
                #[cfg(windows)]
                translated: OnceLock::new(),
            })
        };
        let other = Pending::new(vec![shader("0123456789abcdef")], None);
        assert!(!other.scene_input && !other.screen);
    }

    /// Two creations of one pipeline state share one pending pipeline while
    /// either is alive; other containers, stages or state get their own; and
    /// the entry goes with the last reference (nothing kept for ever).
    #[test]
    fn identical_pipelines_share_one_pending_pipeline() {
        let shader = |stage: &'static str| {
            Arc::new(Shader {
                stage,
                hash: "fedcba9876543210".to_owned(),
                container: Vec::new(),
                #[cfg(windows)]
                translated: OnceLock::new(),
            })
        };
        let (vs, ps, other) = (shader("vertex"), shader("pixel"), shader("pixel"));
        let state = || Some(Box::new(GraphicsState::default()));
        let live = || LIVE.lock().unwrap().as_ref().map_or(0, |m| {
            m.keys().filter(|i| i.shaders.iter().any(|&(_, at)| at == Arc::as_ptr(&vs) as usize)).count()
        });

        let a = shared(vec![vs.clone(), ps.clone()], state());
        let b = shared(vec![vs.clone(), ps.clone()], state());
        assert!(Arc::ptr_eq(&a, &b), "one pipeline state, one pending pipeline");
        assert_eq!(a.key(), Pending::new(vec![vs.clone(), ps.clone()], state()).key());

        // Same hash, another container: not the same.
        let c = shared(vec![vs.clone(), other.clone()], state());
        assert!(!Arc::ptr_eq(&a, &c));
        // Same containers, another state.
        let mut wired = GraphicsState::default();
        wired.rasterizer.FillMode = windows::Win32::Graphics::Direct3D12::D3D12_FILL_MODE_WIREFRAME;
        let d = shared(vec![vs.clone(), ps.clone()], Some(Box::new(wired)));
        assert!(!Arc::ptr_eq(&a, &d));
        // No state (compute-like) against state.
        let e = shared(vec![vs.clone(), ps.clone()], None);
        assert!(!Arc::ptr_eq(&a, &e));
        assert_eq!(live(), 4);

        // Shared while one reference is alive; gone with the last.
        drop(a);
        let f = shared(vec![vs.clone(), ps.clone()], state());
        assert!(Arc::ptr_eq(&b, &f));
        drop((b, f, c, d, e));
        assert_eq!(live(), 0, "no entry outlives its pipeline");

        // Made from many threads at once: still one.
        let made: Vec<Arc<Pending>> = std::thread::scope(|s| {
            let threads: Vec<_> = (0..8).map(|_| s.spawn(|| shared(vec![vs.clone(), ps.clone()], state()))).collect();
            threads.into_iter().map(|t| t.join().unwrap()).collect()
        });
        assert!(made.iter().all(|p| Arc::ptr_eq(p, &made[0])));
        assert_eq!(live(), 1);
        drop(made);
        assert_eq!(live(), 0);
    }

    #[test]
    fn pending_pipeline_is_recorded_for_the_next_launch() {
        let mut p = Pending::new(Vec::new(), None);
        p.key = "pending-pipeline-test".to_owned();
        // Simulate a worker that has taken the job but cannot finish it yet.
        p.queue_state.store(MAKING, Ordering::Relaxed);
        let p = Arc::new(p);

        assert!(!super::super::library::wanted_early(&p.key));
        let r = ready(&p);
        if compute_waits() {
            // A compute pipeline is made on the asking thread (#243,
            // `VICTORY_PIPELINE_COMPUTE_WAIT`, on by default): nothing waits
            // for the next launch.
            assert!(p.made.get().is_some());
            return;
        }
        assert!(r.is_none());
        assert!(p.made.get().is_none());
        assert!(super::super::library::wanted_early(&p.key));
    }

    #[test]
    fn draws_promote_early_pipelines_without_claiming_them_twice() {
        let earlier = Arc::new(Pending::new(Vec::new(), None));
        let promoted = Arc::new(Pending::new(Vec::new(), None));
        let requested = Arc::new(Pending::new(Vec::new(), None));
        let mut queue = Queue::new();

        assert_eq!(queue.push(&earlier, EARLY), Some(true));
        assert_eq!(queue.push(&promoted, EARLY), Some(true));
        assert_eq!(queue.push(&requested, REQUESTED), Some(true));
        assert_eq!(queue.push(&promoted, REQUESTED), Some(false));
        assert_eq!(queue.push(&promoted, REQUESTED), None);

        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &requested));
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &promoted));
        assert_eq!(queue.push(&promoted, REQUESTED), None);
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &earlier));
        assert!(queue.pop(false, 1).is_none());
    }

    #[test]
    fn pipelines_known_to_take_long_leave_workers_for_the_others() {
        let new = || Arc::new(Pending::new(Vec::new(), None));
        let (long, longer, asked, quick) = (new(), new(), new(), new());
        let mut queue = Queue::new();
        for p in [&long, &longer, &asked] {
            assert_eq!(queue.push_as(p, EARLY, true), Some(true));
        }
        assert_eq!(queue.push_as(&quick, EARLY, false), Some(true));
        // The quick one first, then one long one at a time; one a draw asks
        // for waits for nobody.
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &quick));
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &long));
        assert!(queue.pop(false, 1).is_none());
        assert_eq!(queue.push_as(&asked, REQUESTED, true), Some(false));
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &asked));
        assert!(!asked.was_slow.load(Ordering::Relaxed));
        assert!(queue.pop(false, 1).is_none());
        queue.slow_now -= 1;
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &longer));
        assert!(queue.pop(false, 1).is_none());
    }

    /// Passes over the screen go before all others, and workers of their own
    /// take nothing else.
    #[test]
    fn passes_over_the_screen_go_first() {
        let of = |screen| {
            let mut p = Pending::new(Vec::new(), None);
            p.screen = screen;
            Arc::new(p)
        };
        let (world, screen) = (of(false), of(true));
        let mut queue = Queue::new();
        assert_eq!(queue.push(&world, REQUESTED), Some(true));
        assert_eq!(queue.push(&screen, REQUESTED), Some(true));
        assert!(Arc::ptr_eq(&queue.pop(true, 1).unwrap(), &screen));
        assert!(queue.pop(true, 1).is_none());
        assert!(Arc::ptr_eq(&queue.pop(false, 1).unwrap(), &world));
    }
}
