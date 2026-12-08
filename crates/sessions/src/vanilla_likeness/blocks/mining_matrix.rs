//! Generated mining matrix: block x tool, exact STOP_DESTROY tick boundary.
//!
//! VANILLA: server/level/ServerPlayerGameMode.java `handleBlockBreakAction`:
//!   START_DESTROY_BLOCK records `destroyProgressStart = gameTicks` and, if
//!   `getDestroyProgress >= 1.0F`, destroys at once ("insta mine");
//!   STOP_DESTROY_BLOCK computes `progress * (float)(ticksSpentDestroying + 1)`
//!   with `ticksSpentDestroying = gameTicks - destroyProgressStart` and
//!   destroys only if it is `>= 0.7F`; otherwise it only arms the delayed
//!   destroy (no block change in that call). `gameTicks` increments once per
//!   player tick (`ServerPlayerGameMode.tick` from `ServerPlayer.tick`).
//!   Progress = world/level/block/state/BlockBehaviour.java
//!   `getDestroyProgress` = `Player.getDestroySpeed / destroyTime / (canHarvest
//!   ? 30 : 100)`; destroyTime and requiresCorrectToolForDrops from
//!   world/level/block/Blocks.java; tool speeds from Tool/ToolMaterial/
//!   ShearsItem and data tags mineable/*, incorrect_for_*_tool, sword_*,
//!   shears_* (see `generated.rs`, produced by
//!   scripts/vanilla_likeness/blocks_derive.py, and `reference.rs`).
//! PATH: ServerGamePacketListenerImpl.handlePlayerAction →
//!   ServerPlayerGameMode.handleBlockBreakAction → destroyAndAck →
//!   destroyBlock → Level.removeBlock; the change reaches the client with
//!   the next tick's ServerChunkCache.broadcastChangedChunks.
//! EXPECT: with START sent, then exactly n ticks, then STOP, the client
//!   receives the block -> air update within the following tick; with n-1
//!   ticks the block is still the fixture state one tick after STOP.
//!   `$instant` cases break on START alone; `$never` (destroyTime -1) never
//!   break.
//! WHY: packets are handled between ticks, so k harness ticks between START
//!   and STOP give ticksSpentDestroying = k. n is the smallest k with
//!   p*(k+1) >= 0.7F in binary32 arithmetic (generator and `reference.rs`
//!   must agree; checked in every test).
//! DETECTS: wrong hardness, wrong tool speed tier, missing 30/100 harvest
//!   divisor, missing 0.7 tolerance, off-by-one tick counting, wall-clock
//!   based mining, instant-mining everything, missing insta-mine on START.
//! LIMITS: player on ground, dry, no effects/enchantments, default
//!   attributes. The "rejected" check looks only one tick after STOP: the
//!   later delayed destroy (`hasDelayedDestroy`) is not asserted (see
//!   area document, open questions).
use super::generated::for_each_mining_case;
use super::reference::{self, Mods};
use super::util::*;
use crate::vanilla_likeness::vanilla;

/// Support blocks some fixtures need to stay valid (`canSurvive`):
/// LadderBlock attaches to `pos.relative(facing.getOpposite())`; default
/// facing north → support at the south neighbour.
pub async fn place_with_support(
    s: &crate::vanilla_likeness::harness::Server,
    block: &str,
    props: &[(&str, &str)],
    pos: [i32; 3],
) {
    if block == "ladder" {
        s.fixture_block(rel(pos, SOUTH), "stone", &[]).await;
    }
    s.fixture_block(pos, block, props).await;
    s.tick(1).await;
}

fn check_generator(block: &str, tool: &str, n: Option<u32>) -> f32 {
    let p = reference::progress(tool, reference::facts(block), Mods::default());
    let k = if p >= 1.0 {
        None
    } else {
        reference::stop_ticks(p)
    };
    assert_eq!(
        k, n,
        "generator/reference disagree for {block} with {tool} (p={p}); regenerate (harness-level self-check)"
    );
    p
}

pub async fn run_timed(block: &str, props: &[(&str, &str)], tool: &str, n: u32, ticks: u32) {
    let p = check_generator(block, tool, Some(n));
    let (s, a) = setup(tool).await;
    place_with_support(&s, block, props, P).await;
    let state = vanilla::state(block, props);
    assert_eq!(
        block_at(&a, P),
        state,
        "fixture precondition: client must see {}",
        describe(state)
    );
    let m = a.mark();
    start(&a, P, 1);
    s.settle().await;
    s.tick(u64::from(ticks)).await;
    stop(&a, P, 2);
    s.settle().await;
    s.tick(1).await;
    let got = block_at(&a, P);
    let ev = a.events_since(m);
    if ticks >= n {
        assert_eq!(
            got,
            0,
            "vanilla: {block} with {tool}: progress/tick {p}, STOP after {ticks} ticks gives {} >= 0.7 → destroyed; client still sees {}\n{}",
            p * (ticks + 1) as f32,
            describe(got),
            show(&ev)
        );
    } else {
        assert_eq!(
            got,
            state,
            "vanilla: {block} with {tool}: progress/tick {p}, STOP after {ticks} ticks gives {} < 0.7 → not destroyed by STOP; client sees {}\n{}",
            p * (ticks + 1) as f32,
            describe(got),
            show(&ev)
        );
    }
    a.assert_healthy();
}

pub async fn run_instant(block: &str, props: &[(&str, &str)], tool: &str) {
    let p = check_generator(block, tool, None);
    let (s, a) = setup(tool).await;
    place_with_support(&s, block, props, P).await;
    let state = vanilla::state(block, props);
    assert_eq!(block_at(&a, P), state, "fixture precondition");
    let m = a.mark();
    start(&a, P, 1);
    s.settle().await;
    s.tick(1).await;
    let got = block_at(&a, P);
    assert_eq!(
        got,
        0,
        "vanilla: {block} with {tool} has progress {p} >= 1.0 → destroyed on START_DESTROY_BLOCK alone; client sees {}\n{}",
        describe(got),
        show(&a.events_since(m))
    );
    a.assert_healthy();
}

pub async fn run_never(block: &str, props: &[(&str, &str)], tool: &str) {
    assert_eq!(
        reference::progress(tool, reference::facts(block), Mods::default()),
        0.0
    );
    let (s, a) = setup(tool).await;
    place_with_support(&s, block, props, P).await;
    let state = vanilla::state(block, props);
    let m = a.mark();
    start(&a, P, 1);
    s.settle().await;
    s.tick(200).await;
    stop(&a, P, 2);
    s.settle().await;
    s.tick(2).await;
    let got = block_at(&a, P);
    assert_eq!(
        got,
        state,
        "vanilla: destroyTime -1 → getDestroyProgress 0 → never destroyed; client sees {}\n{}",
        describe(got),
        show(&a.events_since(m))
    );
    a.assert_healthy();
}

macro_rules! instant {
    ($name:ident, $block:literal, $props:expr, $tool:literal) => {
        mod $name {
            /// See module documentation (generated case).
            #[tokio::test(start_paused = true)]
            async fn start_destroys_instantly() {
                super::run_instant($block, $props, $tool).await;
            }
        }
    };
}
macro_rules! timed {
    ($name:ident, $block:literal, $props:expr, $tool:literal, 0) => {
        mod $name {
            /// See module documentation (generated case, n = 0: STOP in the
            /// same tick as START is already accepted by the 0.7 tolerance).
            #[tokio::test(start_paused = true)]
            async fn stop_after_n_ticks_accepted() {
                super::run_timed($block, $props, $tool, 0, 0).await;
            }
        }
    };
    ($name:ident, $block:literal, $props:expr, $tool:literal, $n:literal) => {
        mod $name {
            /// See module documentation (generated case).
            #[tokio::test(start_paused = true)]
            async fn stop_after_n_ticks_accepted() {
                super::run_timed($block, $props, $tool, $n, $n).await;
            }
            /// See module documentation (generated case).
            #[tokio::test(start_paused = true)]
            async fn stop_after_n_minus_1_ticks_rejected() {
                super::run_timed($block, $props, $tool, $n, $n - 1).await;
            }
        }
    };
}
macro_rules! never {
    ($name:ident, $block:literal, $props:expr, $tool:literal) => {
        mod $name {
            /// See module documentation (generated case).
            #[tokio::test(start_paused = true)]
            async fn never_destroyed() {
                super::run_never($block, $props, $tool).await;
            }
        }
    };
}

for_each_mining_case!(instant, timed, never);
