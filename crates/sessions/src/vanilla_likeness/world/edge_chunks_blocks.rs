//! Block change broadcasting: `ClientboundBlockUpdatePacket` versus
//! `ClientboundSectionBlocksUpdatePacket`, per-section ordering, tick
//! batching and block-entity data (Awaiting validation).

use super::edge_chunks_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

fn block_packets(ev: &[Event]) -> Vec<String> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::BlockUpdate { pos, state } => Some(format!("Block{pos:?}={state}")),
            Cb::SectionBlocks { updates } => {
                let mut u: Vec<_> = updates.iter().map(|(p, s)| format!("{p:?}={s}")).collect();
                u.sort();
                Some(format!("Section[{}]", u.join(",")))
            }
            _ => None,
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
enum Case {
    /// One block broken.
    Single,
    /// Two blocks in the same section broken before the same tick.
    SameSection,
    /// Two blocks in sections 3 and 4 broken before the same tick.
    TwoSections,
    /// Two blocks in the same section broken before consecutive ticks.
    TwoTicks,
}

/// VANILLA: creative `START_DESTROY_BLOCK` (`ServerPlayerGameMode
///   .handleBlockBreakAction` → `destroyAndAck`) sets air through
///   `ServerLevel.sendBlockUpdated` → `ChunkHolder.blockChanged`, which only
///   records the position per section. `ServerChunkCache.tick` →
///   `broadcastChangedChunks` → `ChunkHolder.broadcastChanges` then sends, per
///   section in ascending index: one change → `ClientboundBlockUpdatePacket`,
///   more → one `ClientboundSectionBlocksUpdatePacket`.
/// EXPECT (watcher, per driven tick; nothing before the first tick): Single →
///   tick 1 [Block]; SameSection → tick 1 [Section with both]; TwoSections →
///   tick 1 [Block y=63, Block y=64]; TwoTicks → tick 1 [Block], tick 2 [Block].
/// DETECTS: immediate per-change sends, per-block packets for a batch, a
///   section packet for one change, wrong section order.
async fn break_batching(b: &Backend, case: Case) {
    let a = b.join("A").await;
    let w = b.join("W").await;
    settle_load(b, &w).await;
    creative(b, &a, "A").await;
    b.set_block([3, 64, 0], "stone", &[]).await;
    for _ in 0..3 {
        pace(b).await;
    }
    let p1 = [2, 63, 0];
    let p2 = match case {
        Case::TwoSections => [3, 64, 0],
        _ => [3, 63, 0],
    };
    let brk = |p: [i32; 3], seq: i32| out::player_action(out::START_DESTROY_BLOCK, p, 1, seq);
    begin_exact(b).await;
    let m = w.mark();
    let ticks = match case {
        Case::Single => {
            send_exact(b, &a, vec![brk(p1, 1)]).await;
            drive(b, &[&w], 3).await.remove(0)
        }
        Case::SameSection | Case::TwoSections => {
            send_exact(b, &a, vec![brk(p1, 1), brk(p2, 2)]).await;
            drive(b, &[&w], 3).await.remove(0)
        }
        Case::TwoTicks => {
            send_exact(b, &a, vec![brk(p1, 1)]).await;
            let mut t = drive(b, &[&w], 1).await.remove(0);
            send_exact(b, &a, vec![brk(p2, 2)]).await;
            t.extend(drive(b, &[&w], 2).await.remove(0));
            t
        }
    };
    end_exact(b).await;
    let all = w.events_since(m);
    let in_ticks: usize = ticks.iter().map(Vec::len).sum();
    let prelude = &all[..all.len().saturating_sub(in_ticks)];
    let blk = |p: [i32; 3]| format!("Block{p:?}=0");
    let want: Vec<Vec<String>> = match case {
        Case::Single => vec![vec![blk(p1)], vec![], vec![]],
        Case::SameSection => {
            vec![
                vec![format!("Section[{:?}=0,{:?}=0]", p1, p2)],
                vec![],
                vec![],
            ]
        }
        Case::TwoSections => vec![vec![blk(p1), blk(p2)], vec![], vec![]],
        Case::TwoTicks => vec![vec![blk(p1)], vec![blk(p2)], vec![]],
    };
    let got: Vec<Vec<String>> = ticks.iter().map(|ev| block_packets(ev)).collect();
    assert!(
        block_packets(prelude).is_empty(),
        "{case:?}: block packets before the tick:\n{}",
        fmt_events(prelude)
    );
    assert_eq!(
        got,
        want,
        "{case:?}: watcher block packets per driven tick\n{}",
        fmt_ticks(&ticks)
    );
    a.assert_healthy();
    w.assert_healthy();
}

/// `ClientboundBlockEntityDataPacket`: BlockPos, block-entity type id, NBT.
fn block_entity_data(ev: &[Event]) -> Vec<([i32; 3], i32)> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::BLOCK_ENTITY_DATA)
        .map(|e| {
            let mut r = Rd::new(&e.raw);
            let pos = r.block_pos().unwrap();
            let kind = r.varint().unwrap();
            r.nbt().unwrap();
            (pos, kind)
        })
        .collect()
}

/// VANILLA: `ChunkHolder.broadcastBlockEntityIfNeeded` → when the new state
///   `hasBlockEntity`, `broadcastBlockEntity` sends `BlockEntity.getUpdatePacket()`
///   after the block packet. `BlockEntity.getUpdatePacket` returns null; chests
///   do not override it, signs do (`SignBlockEntity`:
///   `ClientboundBlockEntityDataPacket.create(this)`).
/// PATH: chest — A places it from the hotbar (`BlockItem.place`); sign — a
///   `/setblock`-equivalent fixture (`Backend::set_block`).
/// EXPECT: chest → the watcher gets a BlockUpdate with a chest state and no
///   BlockEntityData; oak sign → BlockUpdate followed by
///   BlockEntityData(pos, `minecraft:sign`).
/// DETECTS: block-entity packets for entities that have none, missing sign
///   text sync, data before the block.
async fn block_entity_update_after_block(b: &Backend, block: &str, data: Option<&str>) {
    let a = b.join("A").await;
    let w = b.join("W").await;
    settle_load(b, &w).await;
    let p = [2, 64, 1];
    if data.is_none() {
        hotbar(b, &a, "A", &[(0, block, 1)]).await;
    }
    let m = w.mark();
    if data.is_none() {
        a.send(out::use_item_on(
            0,
            [2, 63, 1],
            1,
            [0.5, 1.0, 0.5],
            false,
            1,
        ));
    } else {
        b.set_block(p, block, &[]).await;
    }
    for _ in 0..4 {
        pace(b).await;
    }
    let ev = w.events_since(m);
    let blk = ev.iter().position(
        |e| matches!(e.pkt, Cb::BlockUpdate { pos, state } if pos == p && vanilla::describe_state(state).starts_with(block)),
    );
    assert!(
        blk.is_some(),
        "{block}: BlockUpdate at {p:?}\n{}",
        fmt_events(&ev)
    );
    let got = block_entity_data(&ev);
    match data {
        None => assert!(
            got.is_empty(),
            "{block}: unexpected BlockEntityData {got:?}"
        ),
        Some(kind) => {
            assert_eq!(
                got,
                vec![(p, block_entity_type(kind))],
                "{block}: BlockEntityData"
            );
            let at = ev
                .iter()
                .position(|e| e.id == vanilla::play_cb::BLOCK_ENTITY_DATA)
                .unwrap();
            assert!(
                blk.unwrap() < at,
                "{block}: data must follow the block update"
            );
        }
    }
    a.assert_healthy();
    w.assert_healthy();
}

dual! {
    one_block_change_sends_block_update_on_next_tick: break_batching(Case::Single);
    two_changes_in_one_section_send_one_section_blocks_update: break_batching(Case::SameSection);
    changes_in_two_sections_send_two_block_updates_in_section_order: break_batching(Case::TwoSections);
    changes_in_consecutive_ticks_send_separate_block_updates: break_batching(Case::TwoTicks);
    player_chest_placement_sends_no_block_entity_data: block_entity_update_after_block("chest", None);
    sign_placement_sends_block_entity_data_after_block_update: block_entity_update_after_block("oak_sign", Some("sign"));
}
