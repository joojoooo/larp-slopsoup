//! The card's memory as one budget for the whole layer: what the system
//! allows, what the layer aims to stay under, and what each pool may be
//! asked to give up for it.
//!
//! The system accounts a budget of the card's own memory to the process and
//! does not refuse what goes past it: it moves the excess to the PC's
//! memory, the card then reads it from there, and frames take seconds until
//! the device is removed (two release runs on a card with a budget of
//! 7.1 GB, as a Series S: 11.8 and 13.6 GB in use at the removal). Nothing
//! of the title's sizes itself by the host's card (its budgets are constants
//! by console), so the bound is the layer's to keep. `crate::hostmem` is
//! the account of what each pool holds; this module is what is done with it.
//!
//! **The figures.** The system's budget and use ([`figures`]) are asked once
//! a frame and held: every reader in a frame goes by the same figures, and
//! a copy made on a title thread costs no call into the system. The launch
//! may name a lower budget (`larp run --card-budget`, [`ask`]): for a
//! card other programs share, and for a run on a large card that is to
//! behave as a small one.
//!
//! **The target** is the budget less a margin ([`Figures::target`]): the
//! system's budget moves by hundreds of MB while a title runs, and what no
//! pool names (the runtime's and the driver's own) grows with it. The layer
//! aims to keep the use at or under the target.
//!
//! **The classes.** A pool is of one class ([`Class`]), which says what is
//! done with it when the use nears the target, in this order:
//! - a cache is dropped (the kept mip textures, `crate::mips` `Store::trim`;
//!   free space of the layer's heaps);
//! - what can be placed in the PC's memory instead is placed there
//!   ([`may_place`], asked when a copy is made);
//! - the title's own demand is left to the title, which bounds it by its
//!   stream budget: that budget stepped down while the world ran had the
//!   title retry refused loads tens of thousands of times a frame and shed
//!   slowly, so nothing here moves it; the player can ask for coarser
//!   streamed textures (the texture detail, [`ask_texture_drop`]), which the
//!   title then streams by its own level choice;
//! - the rest is required and is never refused.
//!
//! What was given up is counted in every build and said with the account's
//! line ([`line`]).

use std::sync::Mutex;
use std::sync::atomic::{
    AtomicU64,
    Ordering::{AcqRel, Acquire, Relaxed},
};
use std::time::{Duration, Instant};

use crate::hostmem::Pool;

/// What may be done with a pool's memory when the use nears the target
/// (module comment), in the order it is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Class {
    /// Held to save work, made again from what the title or the layer still
    /// has: dropped first.
    Cache = 0,
    /// On the card for speed, with a variant in the PC's memory.
    Placeable,
    /// What the title streams, bounded by its own stream budget.
    TitleDemand,
    /// What the title's frame cannot do without.
    Required,
}

/// Every class, in [`Class`]'s order, with its name in the line.
pub(crate) const CLASSES: [(Class, &str); 4] = [
    (Class::Cache, "cache"),
    (Class::Placeable, "placeable"),
    (Class::TitleDemand, "the title's streaming"),
    (Class::Required, "required"),
];

/// The class of `pool`'s memory on the card. The streamed textures are two
/// classes in one pool: the kept ones are a cache, counted apart by the
/// caller (`crate::mips::kept_bytes`).
pub(crate) fn class(pool: Pool) -> Class {
    match pool {
        Pool::Streamed | Pool::Geometry => Class::TitleDemand,
        Pool::Copies | Pool::Bind => Class::Placeable,
        Pool::Textures
        | Pool::FedHeap
        | Pool::RayTracing
        | Pool::FrameGen
        | Pool::Sharpen
        | Pool::Upload
        | Pool::ReadBack
        | Pool::Diagnostics
        | Pool::AliasPool => Class::Required,
    }
}

/// The budget the launch asked for, in bytes; 0: the system's.
static ASKED: AtomicU64 = AtomicU64::new(0);

/// The launch names a budget of the card's memory (`larp run
/// --card-budget`), in bytes: it takes the place of the system's where it
/// is lower. Call before the title runs.
pub fn ask(budget: Option<u64>) {
    ASKED.store(budget.unwrap_or(0), Relaxed);
    if let Some(b) = budget {
        tracing::info!("card memory: budget {} MB (--card-budget); the lower of it and the system's holds", b >> 20);
    }
    let on = overbudget_reclaim_enabled();
    tracing::info!(on, "card memory: over-budget idle pool reclaim (overbudget_reclaim)");
}

fn parse_reclaim_switch(value: Option<&std::ffi::OsStr>) -> bool {
    value
        .and_then(|v| v.to_str())
        .map(str::trim)
        .is_none_or(|v| {
            v != "0"
                && !v.eq_ignore_ascii_case("off")
                && !v.eq_ignore_ascii_case("false")
                && !v.eq_ignore_ascii_case("no")
        })
}

/// Whether idle pool draining and WDDM paging-cliff recovery under DXGI
/// over-budget VRAM pressure are enabled (`overbudget_reclaim`, default on).
#[inline]
pub(crate) fn overbudget_reclaim_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| parse_reclaim_switch(larp_core::startup::read_os("overbudget_reclaim").as_deref()))
}

/// Whether the process's reported card memory usage exceeds its DXGI budget.
#[inline]
pub(crate) fn is_over_budget(f: Figures) -> bool {
    f.budget > 0 && f.used > f.budget
}

/// Detects sustained WDDM oversubscription paging cliffs (`used > budget` and
/// average frame time >= 100 ms for 3 consecutive 1 s samples) with a 60 s
/// cooldown between recovery triggers.
pub(crate) struct CliffTracker {
    streak: u32,
    last_trigger_ms: u64,
}

impl CliffTracker {
    pub(crate) const fn new() -> Self {
        Self { streak: 0, last_trigger_ms: 0 }
    }

    pub(crate) fn observe(&mut self, now_ms: u64, over_budget: bool, frame_ms: f64) -> bool {
        if over_budget && frame_ms >= 100.0 {
            self.streak += 1;
        } else {
            self.streak = 0;
            return false;
        }
        if self.streak >= 3 && (self.last_trigger_ms == 0 || now_ms.saturating_sub(self.last_trigger_ms) >= 60_000) {
            self.streak = 0;
            self.last_trigger_ms = now_ms;
            return true;
        }
        false
    }
}

/// The card's memory as the layer goes by it, in bytes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Figures {
    /// The budget: the system's, or the launch's where that is lower.
    pub(crate) budget: u64,
    /// The system's own budget.
    pub(crate) system: u64,
    /// The card's own memory in use, by the system's count.
    pub(crate) used: u64,
}

impl Figures {
    /// What the layer aims to stay under: the budget less a sixteenth of
    /// it, at least [`MARGIN_LEAST`].
    pub(crate) fn target(&self) -> u64 {
        self.budget.saturating_sub((self.budget / 16).max(MARGIN_LEAST))
    }

    /// The free space the streamed textures' heaps are held at while the
    /// use is near the target (`crate::mips` `Store::trim`): what the
    /// textures of the next frames take with no heap made. A sixteenth of
    /// the budget, between [`RESERVE_LEAST`] and [`RESERVE_MOST`].
    pub(crate) fn reserve(&self) -> u64 {
        (self.budget / 16).clamp(RESERVE_LEAST, RESERVE_MOST)
    }
}

/// The least margin between the budget and the target.
const MARGIN_LEAST: u64 = 256 << 20;
/// The bounds of [`Figures::reserve`].
const RESERVE_LEAST: u64 = 256 << 20;
const RESERVE_MOST: u64 = 1 << 30;

/// How long figures are held when no frame begins (a load).
const HELD: Duration = Duration::from_millis(50);

/// The last look at the system: the frame and the time of it, what it
/// gave, the bytes of the streamed textures' heaps then, and the look generation.
struct Look {
    frame: u64,
    at: Option<Instant>,
    figures: Option<Figures>,
    heaps: u64,
    placed_look: u64,
}

static LOOK: Mutex<Look> = Mutex::new(Look {
    frame: 0,
    at: None,
    figures: None,
    heaps: 0,
    placed_look: 0,
});

/// The figures of this frame and the streamed textures' heaps' bytes at the
/// look that gave them; the system is asked at the first call of a frame
/// (and after [`HELD`] where none begins). `None`: the system reports none,
/// or no host is made yet (the frame line's telemetry asks too, and must
/// not make one).
fn look() -> (Option<Figures>, u64) {
    let (figures, heaps, _) = look_state();
    (figures, heaps)
}

fn look_state() -> (Option<Figures>, u64, u64) {
    // Before the look is kept: a later caller with a host gets its own.
    let Some(host) = crate::host::host_if_initialized() else {
        return (
            None,
            0,
            (PLACED_SINCE.load_acquire() >> PLACED_UNITS_BITS) & PLACED_LOOK_MASK,
        );
    };
    let frame = crate::frame::current();
    let mut l = LOOK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if l.at.is_some_and(|at| l.frame == frame && at.elapsed() < HELD) {
        return (l.figures, l.heaps, l.placed_look);
    }
    let asked = ASKED.load(Relaxed);
    l.figures = host.video_memory().map(|[system, used, ..]| Figures {
        budget: if asked == 0 { system } else { system.min(asked) },
        system,
        used,
    });
    l.heaps = crate::texheap::bytes().map_or(0, |[heaps, _]| heaps);
    l.placed_look = reset_placed_word(&PLACED_SINCE);
    (l.frame, l.at) = (frame, Some(Instant::now()));
    add(LOOKS, 1);
    if l.figures.is_some_and(|f| f.used > f.target()) {
        add(LOOKS_OVER, 1);
    }
    (l.figures, l.heaps, l.placed_look)
}

/// The card's memory as the layer goes by it this frame; `None`: the
/// system reports no figures.
pub(crate) fn figures() -> Option<Figures> {
    look().0
}

fn figures_with_look() -> (Option<Figures>, u64) {
    let (figures, _, placed_look) = look_state();
    (figures, placed_look)
}

/// The texture detail the player asked for (`larp_game` `settings.rs`
/// `Target::TextureDetail`): how many levels below the title's choice every
/// streamed texture is asked for, 0 to 2. The title's own band choice is
/// replaced whole by one that takes this many bands off its answer
/// (`apps/larp` `hooks.rs` `stream_band`); the title then drops the
/// levels through its own jobs and sets its own views. Textures loaded
/// whole with their resource have no bands and keep every level.
static TEXTURE_DROP: AtomicU64 = AtomicU64::new(0);

/// Whether the title's band choice is the layer's (`stream_band` placed).
static TEXTURE_DROP_PLACED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The player's texture detail: `levels` below the title's choice.
pub fn ask_texture_drop(levels: u32) {
    let levels = levels.min(MOST_TEXTURE_DROP);
    if TEXTURE_DROP.swap(u64::from(levels), Relaxed) != u64::from(levels) {
        tracing::info!("card memory: streamed textures {levels} levels below the title's choice");
    }
}

/// The most levels [`ask_texture_drop`] takes: the bands are four, and the
/// coarsest stays.
const MOST_TEXTURE_DROP: u32 = 2;

/// The levels below the title's choice; read at every band the title
/// chooses.
pub fn texture_drop() -> u32 {
    TEXTURE_DROP.load(Relaxed) as u32
}

/// The title's band choice is the layer's: [`ask_texture_drop`] reaches it.
pub fn texture_drop_placed() {
    TEXTURE_DROP_PLACED.store(true, Relaxed);
}

/// The texture detail's line for the menu: empty when it takes effect.
pub fn texture_drop_status() -> String {
    if TEXTURE_DROP_PLACED.load(Relaxed) {
        String::new()
    } else {
        larp_core::i18n::text("status.texture_drop_inactive").to_owned()
    }
}

/// Whether the streamed textures' heaps may grow by `bytes`: the use, with
/// what those heaps grew by since the frame's look, stays at or under the
/// target. With no figures, they may.
pub(crate) fn may_grow(bytes: u64) -> bool {
    let (Some(f), at_look) = look() else { return true };
    let grown = crate::texheap::bytes().map_or(0, |[heaps, _]| heaps.saturating_sub(at_look));
    f.used + grown + bytes <= f.target()
}

/// Reserves `bytes` against the card-memory placement budget and returns a
/// token to release with [`release_place`] if placing on card memory fails.
///
/// With no figures, returns a zero-unit reservation so placement may proceed.
pub(crate) fn reserve_place(bytes: u64) -> Option<PlaceReservation> {
    reserve_place_with(&PLACED_SINCE, figures_with_look, bytes)
}

/// Releases an unused placement reservation back into [`PLACED_SINCE`] if the
/// look active when it was reserved is still current.
pub(crate) fn release_place(res: PlaceReservation) {
    release_place_word(&PLACED_SINCE, res);
}

enum ReserveAttempt {
    Reserved(PlaceReservation),
    OverBudget,
    StaleLook,
}

fn try_reserve_for_look(
    placed: &impl PlacedWord,
    expected_look: u64,
    figures: Option<Figures>,
    bytes: u64,
) -> ReserveAttempt {
    let expected_look = expected_look & PLACED_LOOK_MASK;
    let Some(f) = figures else {
        let live_look = (placed.load_acquire() >> PLACED_UNITS_BITS) & PLACED_LOOK_MASK;
        return if live_look == expected_look {
            ReserveAttempt::Reserved(PlaceReservation {
                look: expected_look,
                units: 0,
            })
        } else {
            ReserveAttempt::StaleLook
        };
    };
    let units = bytes.div_ceil(PLACED_UNIT);
    if units > PLACED_UNITS_MASK {
        return ReserveAttempt::OverBudget;
    }
    let cap = f.budget / 10 * 8;
    let mut saw_stale = false;
    let updated = placed.update(|cur| {
        let look = (cur >> PLACED_UNITS_BITS) & PLACED_LOOK_MASK;
        if look != expected_look {
            saw_stale = true;
            return None;
        }
        saw_stale = false;
        let cur_units = cur & PLACED_UNITS_MASK;
        let Some(new_units) = cur_units
            .checked_add(units)
            .filter(|&u| u <= PLACED_UNITS_MASK)
        else {
            return None;
        };
        let total = f.used.saturating_add(new_units.saturating_mul(PLACED_UNIT));
        (total <= cap).then_some((look << PLACED_UNITS_BITS) | new_units)
    });
    match updated {
        Ok(_) => ReserveAttempt::Reserved(PlaceReservation {
            look: expected_look,
            units,
        }),
        Err(_) if saw_stale => ReserveAttempt::StaleLook,
        Err(_) => ReserveAttempt::OverBudget,
    }
}

fn reserve_place_with<W: PlacedWord>(
    placed: &W,
    mut snapshot: impl FnMut() -> (Option<Figures>, u64),
    bytes: u64,
) -> Option<PlaceReservation> {
    for _ in 0..8 {
        let (figures, expected_look) = snapshot();
        match try_reserve_for_look(placed, expected_look, figures, bytes) {
            ReserveAttempt::Reserved(res) => return Some(res),
            ReserveAttempt::OverBudget => return None,
            ReserveAttempt::StaleLook => {}
        }
    }
    None
}

fn release_place_word(placed: &impl PlacedWord, res: PlaceReservation) {
    if res.units == 0 {
        return;
    }
    let _ = placed.update(|cur| {
        let look = (cur >> PLACED_UNITS_BITS) & PLACED_LOOK_MASK;
        if look != res.look {
            return None;
        }
        let cur_units = cur & PLACED_UNITS_MASK;
        let new_units = cur_units.saturating_sub(res.units);
        Some((look << PLACED_UNITS_BITS) | new_units)
    });
}

/// Whether a copy of title memory of `bytes` may be made in the card's
/// memory instead of the PC's (`crate::shadow`): with it the use stays
/// under four fifths of the budget. Copies are made as the world loads,
/// before its textures and targets are on the card: the fifth is theirs.
/// With no figures, it may. What was allowed since the frame's look is
/// counted with the use: a load makes many copies between two looks.
pub(crate) fn may_place(bytes: u64) -> bool {
    reserve_place(bytes).is_some()
}

/// Whether the host copies of the title's alias pool share memory as the
/// title's resources share pages (`crate::poolheap`): on a card whose
/// budget is under [`SHARE_UNDER`]. Sharing saves memory and nothing else,
/// so a card with room keeps a host copy of its own for each resource.
/// `alias_share=1` or `0` says it for the run, whatever the card.
pub(crate) fn share_pool() -> bool {
    static ASKED: std::sync::LazyLock<Option<bool>> =
        std::sync::LazyLock::new(|| match larp_core::startup::read("alias_share").as_deref() {
            Ok("1") => Some(true),
            Ok("0") => Some(false),
            _ => None,
        });
    // By the first figures there are, and then for the run: the budget
    // moves while the title runs, and a pool laid out is not taken apart.
    static BY_BUDGET: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    ASKED.unwrap_or_else(|| match BY_BUDGET.get() {
        Some(&share) => share,
        None => figures().is_some_and(|f| *BY_BUDGET.get_or_init(|| f.budget < SHARE_UNDER)),
    })
}

/// The budget under which the alias pool's host copies share memory
/// ([`share_pool`]): as a Series S, with a host copy each, the layer held
/// 9.4 to 9.7 GB on the card. (The system's budget is under the card's
/// size: a card of 10 GB has about 9.)
const SHARE_UNDER: u64 = 10 << 30;

const PLACED_UNIT: u64 = 4096;
const PLACED_UNITS_BITS: u32 = 40;
const PLACED_UNITS_MASK: u64 = (1 << PLACED_UNITS_BITS) - 1;
const PLACED_LOOK_BITS: u32 = 64 - PLACED_UNITS_BITS;
const PLACED_LOOK_MASK: u64 = (1 << PLACED_LOOK_BITS) - 1;

trait PlacedWord {
    fn load_acquire(&self) -> u64;
    fn update(&self, f: impl FnMut(u64) -> Option<u64>) -> Result<u64, u64>;
}

impl PlacedWord for AtomicU64 {
    fn load_acquire(&self) -> u64 {
        self.load(Acquire)
    }

    fn update(&self, f: impl FnMut(u64) -> Option<u64>) -> Result<u64, u64> {
        self.fetch_update(AcqRel, Acquire, f)
    }
}

/// An active budget reservation from [`reserve_place`], tied to the look
/// active when it was issued so stale releases after a fresh look are no-ops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlaceReservation {
    look: u64,
    units: u64,
}

/// The current look generation (upper 24 bits) and [`PLACED_UNIT`]s reserved
/// since the last look at the system (lower 40 bits).
static PLACED_SINCE: AtomicU64 = AtomicU64::new(0);

fn reset_placed_word(placed: &impl PlacedWord) -> u64 {
    let mut next_look = 0;
    let _ = placed.update(|cur| {
        next_look = ((cur >> PLACED_UNITS_BITS).wrapping_add(1)) & PLACED_LOOK_MASK;
        Some(next_look << PLACED_UNITS_BITS)
    });
    next_look
}

// What was given up and what went past the target, since the last line.
const LOOKS: usize = 0;
const LOOKS_OVER: usize = 1;
/// Kept textures dropped for the target, and their bytes.
pub(crate) const KEPT_DROPPED: usize = 2;
pub(crate) const KEPT_DROPPED_BYTES: usize = 3;
/// Textures placed in a heap made past the target (no room in the heaps
/// there were), and textures larger than a heap, given one of their own.
pub(crate) const PAST_TARGET: usize = 4;
pub(crate) const OWN_HEAP: usize = 5;
/// Streamed textures placed; those of them placed on 4 KiB, and the bytes
/// that took less than the default alignment would have
/// (`crate::texheap`).
pub(crate) const PLACED: usize = 6;
pub(crate) const PLACED_SMALL: usize = 7;
pub(crate) const PLACED_SMALL_SAVED: usize = 8;
const COUNTS: usize = 9;

static COUNT: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];

/// Counts `n` of `what` (one of the constants above).
pub(crate) fn add(what: usize, n: u64) {
    COUNT[what].fetch_add(n, Relaxed);
}

fn format_staging_placements(
    [card_mapped, upload_fallback, upload_over_budget]: [u64; 3],
) -> String {
    format!(
        "; staging placed: {card_mapped} card-mapped, {upload_fallback} upload fallback, {upload_over_budget} upload \
         over-budget"
    )
}

fn format_no_figures_line(staging: [u64; 3]) -> String {
    format!(
        "; the card's budget: the system reports no figures, so nothing is bounded{}",
        format_staging_placements(staging)
    )
}

/// The budget's part of the account's line (`crate::hostmem` `line`), with
/// `kept` bytes of kept textures and the account `a`; the counts are since
/// the last call.
pub(crate) fn line(a: &crate::hostmem::Account, kept: u64) -> String {
    let c: [u64; COUNTS] = std::array::from_fn(|i| COUNT[i].swap(0, Relaxed));
    let staging = crate::staging::take_placement_counts();
    let mb = |b: u64| b >> 20;
    let Some(f) = figures() else {
        return format_no_figures_line(staging);
    };
    let mut by = [0u64; CLASSES.len()];
    for (pool, bytes) in a.largest(crate::hostmem::Place::Card) {
        by[class(pool) as usize] += bytes;
    }
    // The kept textures are the streamed pool's cache; the heaps' free
    // space is nobody's.
    let kept = kept.min(by[Class::TitleDemand as usize]);
    by[Class::TitleDemand as usize] -= kept;
    by[Class::Cache as usize] += kept + a.free[crate::hostmem::Place::Card as usize];
    let named: u64 = by.iter().sum();
    by[Class::Required as usize] += f.used.saturating_sub(named);
    let classes = CLASSES.iter().map(|&(class, name)| format!("{name} {}", mb(by[class as usize]))).collect::<Vec<_>>().join(", ");
    let heaps = crate::texheap::blocks().map_or(String::new(), |[blocks, pooled, all]| {
        format!(
            "; the streamed textures' heaps: {blocks} of {} MB, {} MB in heaps of one texture",
            mb(crate::texheap::BLOCK),
            mb(all.saturating_sub(pooled))
        )
    });
    let staging_text = format_staging_placements(staging);
    format!(
        "; the card's budget: target {} of a budget of {}{}, the use {} it by {}; by class: {classes} (what no pool names \
         is with the required){heaps}; since the last line: {} of {} looks over the target, {} kept textures dropped for \
         it ({} MB), {} textures placed in a heap made past it, {} given a heap of their own; of {} streamed textures \
         placed {} on 4 KiB, {} MB less than at 64 KiB{staging_text}",
        mb(f.target()),
        mb(f.budget),
        if f.budget < f.system { " (--card-budget)" } else { "" },
        if f.used > f.target() { "over" } else { "under" },
        mb(f.used.abs_diff(f.target())),
        c[LOOKS_OVER],
        c[LOOKS],
        c[KEPT_DROPPED],
        mb(c[KEPT_DROPPED_BYTES]),
        c[PAST_TARGET],
        c[OWN_HEAP],
        c[PLACED],
        c[PLACED_SMALL],
        mb(c[PLACED_SMALL_SAVED]),
    )
}

#[cfg(test)]
mod placement_budget_tests {
    use super::*;

    #[test]
    fn only_one_racing_request_can_take_the_last_bytes() {
        let placed = AtomicU64::new(0);
        let figures = Some(Figures {
            system: 100 << 20,
            budget: 100 << 20,
            used: (80 << 20) - PLACED_UNIT,
        });
        let barrier = std::sync::Barrier::new(8);
        let winners = std::thread::scope(|s| {
            let workers: Vec<_> = (0..8)
                .map(|_| {
                    s.spawn(|| {
                        barrier.wait();
                        reserve_place_with(&placed, || (figures, 0), PLACED_UNIT).is_some()
                    })
                })
                .collect();
            workers.into_iter().map(|w| usize::from(w.join().unwrap())).sum::<usize>()
        });
        assert_eq!(winners, 1);
        assert_eq!(placed.load(Relaxed) & PLACED_UNITS_MASK, 1);
        assert!(reserve_place_with(&placed, || (figures, 0), PLACED_UNIT).is_none());
        assert_eq!(placed.load(Relaxed) & PLACED_UNITS_MASK, 1);
    }

    #[test]
    fn failed_place_reservation_refunds_budget_within_same_look() {
        let placed = AtomicU64::new(0);
        let budget = 8u64 << 30;
        let cap = budget / 10 * 8;
        let figures = Some(Figures {
            system: budget,
            budget,
            used: cap - (40 << 20),
        });

        let res_32 = reserve_place_with(&placed, || (figures, 0), 32 << 20)
            .expect("32 MiB fits under 40 MiB headroom");
        assert!(
            reserve_place_with(&placed, || (figures, 0), 16 << 20).is_none(),
            "held 32 MiB reservation must block another 16 MiB within 40 MiB headroom"
        );

        release_place_word(&placed, res_32);

        let res_16a = reserve_place_with(&placed, || (figures, 0), 16 << 20)
            .expect("releasing failed 32 MiB reservation must unblock 16 MiB");
        let res_16b = reserve_place_with(&placed, || (figures, 0), 16 << 20)
            .expect("second 16 MiB fits under 40 MiB headroom");
        assert!(reserve_place_with(&placed, || (figures, 0), 16 << 20).is_none());
        release_place_word(&placed, res_16a);
        release_place_word(&placed, res_16b);
        assert_eq!(placed.load(Relaxed) & PLACED_UNITS_MASK, 0);
    }

    #[test]
    fn stale_place_reservation_after_reset_does_not_refund_new_look() {
        let placed = AtomicU64::new(0);
        let budget = 8u64 << 30;
        let cap = budget / 10 * 8;
        let figures = Some(Figures {
            system: budget,
            budget,
            used: cap - (40 << 20),
        });

        let stale = reserve_place_with(&placed, || (figures, 0), 32 << 20)
            .expect("32 MiB fits in look 0");
        let look1 = reset_placed_word(&placed);
        assert_eq!(look1, 1);

        let current = reserve_place_with(&placed, || (figures, look1), 16 << 20)
            .expect("16 MiB fits in look 1");
        release_place_word(&placed, stale);

        assert_eq!(
            placed.load(Relaxed) & PLACED_UNITS_MASK,
            (16 << 20) / PLACED_UNIT,
            "stale release from look 0 must not refund or underflow look 1"
        );
        assert!(
            reserve_place_with(&placed, || (figures, look1), 32 << 20).is_none(),
            "look 1 must retain its 16 MiB reservation after stale release"
        );

        release_place_word(&placed, current);
        assert_eq!(placed.load(Relaxed) & PLACED_UNITS_MASK, 0);
    }

    #[test]
    fn reserve_place_without_figures_allows_placement_and_ignores_release() {
        let placed = AtomicU64::new(0);
        let res = reserve_place_with(&placed, || (None, 0), 32 << 20)
            .expect("no-figures path permits placement");
        assert_eq!(res, PlaceReservation { look: 0, units: 0 });
        assert_eq!(placed.load(Relaxed), 0);
        release_place_word(&placed, res);
        assert_eq!(placed.load(Relaxed), 0);
    }

    #[test]
    fn no_figures_line_reports_staging_placements() {
        let line = format_no_figures_line([3, 1, 2]);
        assert!(
            line.contains(
                "; staging placed: 3 card-mapped, 1 upload fallback, 2 upload over-budget"
            ),
            "{line}"
        );
    }
}

#[cfg(test)]
mod overbudget_tests {
    use std::ffi::OsStr;

    use super::{CliffTracker, Figures, is_over_budget, parse_reclaim_switch};

    #[test]
    fn reclaim_switch_defaults_on_and_honors_disable_words() {
        assert!(parse_reclaim_switch(None));
        assert!(parse_reclaim_switch(Some(OsStr::new(""))));
        assert!(parse_reclaim_switch(Some(OsStr::new("1"))));
        assert!(parse_reclaim_switch(Some(OsStr::new("on"))));
        for off in ["0", "off", "OFF", "false", "FALSE", "no", "NO", " 0 ", "off\r\n"] {
            assert!(!parse_reclaim_switch(Some(OsStr::new(off))), "{off:?} should disable");
        }
    }

    #[test]
    fn is_over_budget_requires_positive_budget_and_strict_excess() {
        assert!(!is_over_budget(Figures { budget: 0, system: 0, used: 100 }));
        assert!(!is_over_budget(Figures { budget: 1000, system: 1000, used: 1000 }));
        assert!(is_over_budget(Figures { budget: 1000, system: 1000, used: 1001 }));
    }

    #[test]
    fn cliff_tracker_triggers_after_three_slow_overbudget_samples_and_cools_down() {
        let mut tracker = CliffTracker::new();
        assert!(!tracker.observe(1_000, true, 110.0));
        assert!(!tracker.observe(2_000, true, 120.0));
        // Recovery resets the streak.
        assert!(!tracker.observe(3_000, false, 120.0));
        assert!(!tracker.observe(4_000, true, 120.0));
        assert!(!tracker.observe(5_000, true, 50.0));

        // 3 consecutive slow over-budget samples trigger.
        assert!(!tracker.observe(6_000, true, 100.0));
        assert!(!tracker.observe(7_000, true, 115.0));
        assert!(tracker.observe(8_000, true, 125.0));

        // Suppressed during 60s cooldown even after 3 more slow samples.
        assert!(!tracker.observe(9_000, true, 125.0));
        assert!(!tracker.observe(10_000, true, 125.0));
        assert!(!tracker.observe(11_000, true, 125.0));

        // Fires again once 60s have elapsed since last trigger (8_000 + 60_000 = 68_000).
        assert!(!tracker.observe(66_000, true, 125.0));
        assert!(!tracker.observe(67_000, true, 125.0));
        assert!(tracker.observe(68_000, true, 125.0));
    }
}
