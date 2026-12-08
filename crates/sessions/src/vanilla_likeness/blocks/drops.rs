//! Generated block-drop cases (loot_table/blocks/*.json, no enchantments,
//! no explosion), one test per (block, tool).
//!
//! VANILLA: `server/level/ServerPlayerGameMode.destroyBlock` →
//!   `Block.playerDestroy` → `Block.dropResources(state, level, pos,
//!   blockEntity, player, tool)` → `getDrops` evaluates
//!   `loot_table/blocks/<block>.json` with the tool in the TOOL parameter →
//!   `popResource` spawns one `ItemEntity` per resulting stack. When
//!   `requiresCorrectToolForDrops` and the tool is not correct
//!   (`Player.hasCorrectToolForDrops`), `ServerPlayerGameMode.destroyBlock` computes
//!   `canDestroy = player.hasCorrectToolForDrops(state)` and calls
//!   `playerDestroy` only `if (changed && canDestroy)`, so nothing drops.
//! PATH: START_DESTROY (and, for timed cases, n ticks then STOP_DESTROY) as
//!   in `mining_matrix.rs`; the drops are spawned during the destroy call
//!   and paired to the miner (AddEntity + SetEntityData index 8
//!   `ItemEntity.DATA_ITEM`) on the next server tick.
//! EXPECT: the multiset of item stacks spawned by the break (summed per item
//!   from each new item entity's first DATA_ITEM value) equals the
//!   generated expectation; an empty expectation means no item entity at
//!   all, checked over 5 ticks after the block is confirmed destroyed.
//! WHY: the block is mined to FULL progress: STOP is sent after the
//!   smallest k with `progress * (k + 1) >= 1.0F` (binary32), from
//!   `reference::progress`. Vanilla's server accepts this (>= 0.7).
//!   The 0.7 boundary itself is tested in `mining_matrix.rs`;
//!   using it here would let a mining-tolerance defect hide the loot
//!   result. The generator's n = -1 (insta-mine on START) is kept. Each entity's spawn-time stack is
//!   used so later `ItemEntity.mergeWithNeighbours` (every 2 or 40 ticks per
//!   `ItemEntity.tick`) cannot change the observed totals.
//! DETECTS: wrong loot item, wrong count, drops with the wrong tool, missing
//!   drops, extra drops, silk-touch/ore-style tables applied incorrectly.
//! LIMITS: only tables the generator proved deterministic for this player
//!   and tool (see `generated::NONDETERMINISTIC`). The 5-tick window is a
//!   wait bound; it does not assert the exact pairing tick.
use super::mining_matrix::place_with_support;
use super::util::*;
use crate::vanilla_likeness::vanilla;
use std::collections::BTreeMap;

pub async fn run_drop(
    block: &str,
    props: &[(&str, &str)],
    tool: &str,
    n: i32,
    want: &[(&str, i32)],
) {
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
    if n >= 0 {
        let p = super::reference::progress(
            tool,
            super::reference::facts(block),
            super::reference::Mods::default(),
        );
        assert!(
            p > 0.0 && p < 1.0,
            "generator says timed break (n={n}) but reference progress is {p}"
        );
        let mut k = 0u64;
        while p * ((k + 1) as f32) < 1.0 {
            k += 1;
            assert!(
                k < 100_000,
                "unbounded full-progress loop for {block}/{tool}"
            );
        }
        s.tick(k).await;
        stop(&a, P, 2);
        s.settle().await;
    }
    s.tick(1).await;
    let got_state = block_at(&a, P);
    assert_eq!(
        got_state,
        0,
        "precondition: {block} with {tool} must be destroyed (mined to full progress) before drops can be judged; client sees {}\n{}",
        describe(got_state),
        show(&a.events_since(m))
    );
    let mut expected: BTreeMap<String, i32> = BTreeMap::new();
    for (item, count) in want {
        *expected.entry((*item).to_owned()).or_default() += count;
    }
    s.tick(5).await;
    let ev = a.events_since(m);
    let mut got: BTreeMap<String, i32> = BTreeMap::new();
    let mut unnamed = 0;
    for (_, _, _, stack) in item_drops(&ev) {
        match stack {
            Some((name, count)) => *got.entry(name).or_default() += count,
            None => unnamed += 1,
        }
    }
    assert_eq!(
        unnamed,
        0,
        "item entities without a DATA_ITEM stack\n{}",
        show(&ev)
    );
    assert_eq!(
        got,
        expected,
        "vanilla loot_table/blocks/{block}.json broken with {tool}: drops (summed spawn stacks)\n{}",
        show(&ev)
    );
    a.assert_healthy();
}

macro_rules! drop_case {
    ($name:ident, $block:literal, $props:expr, $tool:literal, $n:literal, $want:expr) => {
        /// See module documentation (generated drop case).
        #[tokio::test(start_paused = true)]
        async fn $name() {
            super::run_drop($block, $props, $tool, $n, $want).await;
        }
    };
}
mod cases {
    use super::super::generated::for_each_drop_case;
    for_each_drop_case!(drop_case);
}
