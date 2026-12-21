//! Bundle protocol slice — queue item "bundle live-vs-legacy"
//! (`.agent-state/SCOUT_PROTOCOL_PACKETS.md` partial families `bundle` #11 and
//! `bundle_item_selected`). **Awaiting validation** — authored from `unz/` only;
//! every cite below was re-verified by direct read while authoring.
//!
//! ## Live-vs-legacy resolution (the memo question, answered from `unz/`)
//!
//! `ClientboundBundlePacket` is the **live** (server-side, in-memory) packet:
//! - `network/protocol/game/ClientboundBundlePacket.java:9-21` — a
//!   `BundlePacket<ClientGamePacketListener>` carrying sub-packets; its handler
//!   `ClientGamePacketListener.handleBundlePacket` is client-side only
//!   (`ClientGamePacketListener.java:232`; `unz/` has no client package).
//! - Live send sites: `server/level/ServerEntity.java:322-328` (`addPairing`
//!   wraps AddEntity + initial metadata in one bundle) and `:221` (hurting
//!   projectile: `SetEntityMotion` + `ProjectilePower` bundled).
//! - It is **never encoded on the wire**: `network/PacketBundleUnpacker.java:14-28`
//!   (outbound encoder) expands every bundle packet via
//!   `BundlerInfo.createForPacket(...).unbundlePacket`
//!   (`network/protocol/BundlerInfo.java:22-33`) into
//!   `[delimiter, sub-packets..., delimiter]` before the wire codec.
//! - The wire ("legacy") form is therefore delimiter-framed:
//!   `ClientboundBundleDelimiterPacket` (`.../game/ClientboundBundleDelimiterPacket.java:7-17`),
//!   registered via `GameProtocols.java:68` `withBundlePacket(CLIENTBOUND_BUNDLE, ...)`.
//! - The same-build datagen report confirms it: `packets.json` (via
//!   `scripts/vanilla_likeness/derive.py:55-56`, "bundle delimiter occupies
//!   clientbound ID 0") contains **no** `minecraft:bundle` clientbound entry —
//!   `generated/ids.rs` `play_cb` has `BUNDLE_DELIMITER = 0x00` and no `BUNDLE`
//!   constant. A conforming server physically cannot emit the bundle packet id.
//!
//! Serverbound side: `ServerboundSelectBundleItemPacket(slotId,
//! selectedItemIndex)` (`.../game/ServerboundSelectBundleItemPacket.java:11-33`,
//! two VarInts; constructor throws IAE for `selectedItemIndex < 0 && != -1`) →
//! `ServerGamePacketListenerImpl.handleBundleItemSelectedPacket:595-598` →
//! `AbstractContainerMenu.setSelectedBundleItemIndex:371-378` (bounds
//! `0 <= slotIndex < slots.size()`) → `BundleItem.toggleSelectedItem` →
//! `BundleContents.Mutable.toggleSelectedItem:277-279`. The bundle's storage is
//! the **item component** `minecraft:bundle_contents`
//! (`world/item/component/BundleContents.java:33-44`: list of
//! `ItemStackTemplate`; `selectedItem` is NOT wire-serialized) — not a container
//! menu; there is no bundle GUI packet. The only server-observable effect of a
//! selection change is throw order: `BundleItem.use:166-170` starts a 200-tick
//! use (`getUseDuration:247-250`), `onUseTick:234-245` drops contents on the
//! first tick and then every 2 ticks while `ticksRemaining < 190`, and
//! `BundleContents.Mutable.removeOne:285-297` removes
//! `items[selectedItem]` when in bounds, else `items[0]`, clearing the
//! selection afterwards.
//!
//! ## Dedup (read-only grep of the suite)
//!
//! Overlaps recorded, non-duplicate assertions below:
//! - `protocol/state_transitions.rs:396` brackets ONE spawned cow's AddEntity
//!   with delimiters (existence only).
//! - `world/edge_chunks_track.rs:176` asserts the exact pairing bundle CONTENTS
//!   for one watcher.
//! - `world/edge_waudit_trk_move.rs:230` asserts the hurting-projectile bundle
//!   framing (motion + power).
//! - `world/edge_session_misc.rs:139` `bundle_selection_bounds` covers the SB
//!   constructor validation (-2 kick) and out-of-range-slot silence.
//! New here: (a) the GLOBAL strict-alternation invariant (no nesting, no
//! orphan delimiter across a multi-bundle session) + both pairings contained
//! in distinct pairs — a consequence of `BundlerInfo.unbundlePacket` emitting
//! exactly two delimiters per bundle and no other delimiter source existing;
//! (b) the SB-select → component → throw-order effect chain in three distinct
//! branches (selected-first, default-first, re-select toggles off). The SB
//! encoder at `world/edge_session_support.rs:325` is `pub(super)`; this module
//! carries a local copy per AUTHORING §4 (cite: the record's STREAM_CODEC).
//!
//! ## Classification (read-only trace before running; updated with the first
//! executed results — see VALIDATION status)
//!
//! - T1 (`bundle_wire_form_is_delimiter_framed_pairing`): predicted GREEN on
//!   SmolMC (delimiter emission "exists" per the scout memo) — OBSERVED
//!   RED on SmolMC instead: the window contains zero delimiters, matching the
//!   INHERITED red of `state_transitions::entity_pairing_wraps_add_entity_and_metadata_in_bundle_delimiter`
//!   at base revision (verified: exit 101, "open=None, close=None"). Class
//!   MISSING (no delimiter/bundle framing emitted at all — grep finds no
//!   delimiter send site in `crates/sessions/src/replication/`). Stock: GREEN
//!   after fixing a TEST-BUG in this scenario (a global "zero `Cb::Other`"
//!   assertion was wrong — the harness leaves BUNDLE_DELIMITER id 0 and
//!   TICKING_STEP 0x83 undecoded as Other; removed, see the scenario NOTE).
//! - T2–T4: SmolMC has NO bundle gameplay: no `bundle_contents` arm in
//!   `crates/protocol-777/src/components.rs` `validate` (default branch
//!   `_ => return Err(E::UnexpectedPacket)`), so the fixture cannot build the
//!   patch and panics MISSING FUNCTIONALITY (documented setup mask — valid red
//!   per AUTHORING §4/§6). Stock: all three GREEN on first run — the
//!   select→component→throw-order expectation chain is validated against live
//!   vanilla 26.3.
//!
//! ## Uncovered branches (declared, not asserted)
//!
//! - `BundlerInfo.BUNDLE_SIZE_LIMIT = 4096` ISE (`BundlerInfo.java:44-46`) and
//!   terminal-in-bundle DecoderException (`PacketBundlePacker.java:42-47`):
//!   CLIENT-side inbound pipeline; the server never constructs such bundles
//!   (its only send sites bundle 2-3 packets).
//! - `ClientGamePacketListener.handleBundlePacket` handling: client-only.
//! - `selectedItem` wire absence: nothing sends it; no server observable.
//! - Out-of-range positive index (e.g. 5 with 2 items): same observable
//!   branch as the no-selection default (`indexIsOutsideAllowedBounds` true →
//!   `removeOne` index 0); constructor-level validation is covered by
//!   `edge_session_misc::bundle_selection_bounds`.
//! - Sound branches (`BUNDLE_INSERT/REMOVE_ONE/DROP_CONTENTS`), item-area
//!   component semantics (weights, bundle-in-bundle, beehive), `onDestroyed`.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Wr;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// Paired `smolmc` (normal suite) and `stock` (`#[ignore]`, live vanilla 26.3)
/// tests from one shared scenario body, mirroring `protocol/packet_cursor.rs`.
macro_rules! bundle_scenario {
    ($name:ident, $body:path) => {
        mod $name {
            use super::*;
            #[tokio::test(start_paused = true)]
            async fn smolmc() {
                let b = Backend::smolmc(Spec::survival()).await;
                $body(&b).await;
            }
            #[tokio::test]
            #[ignore = "needs the stock 26.3 reference server"]
            async fn stock() {
                let b = Backend::stock("smolmc-flat").await;
                $body(&b).await;
            }
        }
    };
}

/// `ItemEntity.DATA_ITEM` metadata index: Entity defines 8 accessors
/// (indices 0-7), ItemEntity's first and only accessor is index 8
/// (`world/entity/item/ItemEntity.java:45`; same derivation as
/// `items/mod.rs:238-242`).
const ITEM_DATA_INDEX: u8 = 8;

/// `ServerboundSelectBundleItemPacket.STREAM_CODEC`
/// (`.../game/ServerboundSelectBundleItemPacket.java:14,24-27`): VarInt slotId,
/// VarInt selectedItemIndex. Local copy (the `world` one is `pub(super)`).
fn select_bundle(slot: i32, index: i32) -> Vec<u8> {
    Wr::packet(vanilla::play_sb::BUNDLE_ITEM_SELECTED)
        .varint(slot)
        .varint(index)
        .finish()
}

/// `AddEntity` events for item entities (`EntityTypes.ITEM`) since a mark.
fn item_spawns(ev: &[Event]) -> Vec<(usize, i32)> {
    let kind = vanilla::entity_type("item");
    ev.iter()
        .enumerate()
        .filter_map(|(i, e)| match &e.pkt {
            Cb::AddEntity { id, kind: k, .. } if *k == kind => Some((i, *id)),
            _ => None,
        })
        .collect()
}

/// Latest `ItemStack` metadata (index 8) for entity `id`.
fn data_item(ev: &[Event], id: i32) -> Option<(String, i32)> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => values.iter().find_map(|(_k, v)| {
            matches!(v, MetaValue::Stack(_)).then(|| match v {
                MetaValue::Stack(s) => (s.name().to_string(), s.count),
                _ => unreachable!(),
            })
        }),
        _ => None,
    })
}

/// Fixture: a bundle x1 with contents `[stone, dirt]` (template indices 0, 1)
/// in hotbar slot 0 (menu slot 36), verified on the client's inventory mirror.
///
/// SmolMC setup mask: `components::validate` has no `bundle_contents` arm
/// (default `Err`), so `Builder::set` fails and the fixture panics with
/// MISSING FUNCTIONALITY — a valid red per AUTHORING, never a silent skip.
async fn give_bundle(b: &Backend, c: &Client, name: &str) {
    let stone = vanilla::item_id("stone");
    let dirt = vanilla::item_id("dirt");
    let bundle = vanilla::item_id("bundle");
    match b {
        Backend::SmolMc(s) => {
            // `BundleContents.STREAM_CODEC` (`BundleContents.java:42-44`):
            // list of `ItemStackTemplate`; each template on the wire is
            // VarInt item, VarInt count, VarInt added, VarInt removed
            // (`ItemStackTemplate.java:27` + `harness/packets.rs`
            // `read_stack_template`). Empty patch => added/removed counts 0.
            let mut w = Wr(vec![]);
            w.varint(2);
            for id in [stone, dirt] {
                w.varint(id).varint(1).varint(0).varint(0);
            }
            let ty = smolmc_protocol_777::components::type_id("bundle_contents")
                .expect("bundle_contents registered component type");
            let mut builder = smolmc_protocol_777::components::Builder::new();
            builder.set(ty, w.0).unwrap_or_else(|e| {
                panic!(
                    "MISSING FUNCTIONALITY: SmolMC cannot represent a bundle_contents \
                     item patch (components::validate default branch refused ty {ty}: {e:?})"
                )
            });
            let patch = smolmc_protocol_777::components::intern(builder.build())
                .expect("intern bundle_contents patch");
            let item = smolmc_protocol_777::pvp::Item::with_components(bundle, 1, 0, patch)
                .expect("bundle x1 with contents patch");
            s.with_game(c, |g| {
                g.inventory.slots[36] = item;
            })
            .await;
            s.push_inventory(c).await;
        }
        Backend::Stock(s) => {
            // `ItemStackTemplate.MAP_CODEC` (`ItemStackTemplate.java:24`):
            // `id` required, `count` optional (default 1), `components`
            // optional. `BundleContents.CODEC` = list of templates
            // (`BundleContents.java:39-41`). `Items.java:1501`: bundle
            // stacksTo(1), default BUNDLE_CONTENTS EMPTY.
            s.run(
                &format!(
                    "item replace entity {name} hotbar.0 with \
                     minecraft:bundle[minecraft:bundle_contents=[\
                     {{id:\"minecraft:stone\"}},{{id:\"minecraft:dirt\"}}]]"
                ),
                "Replaced ",
            )
            .await;
            s.quiet().await;
        }
    }
    b.tick(1).await;
    // Fixture verification: the client mirror must show the bundle with both
    // templates (precondition only — never the behaviour under test).
    let held = c.st().inventory.get(36).cloned().unwrap_or_default();
    assert_eq!(held.name(), "bundle", "fixture: slot 36 must hold a bundle");
    let contents = held.components.iter().find_map(|(ty, v)| {
        (*ty == vanilla::component_id("bundle_contents"))
            .then(|| v)
            .and_then(|v| match v {
                crate::vanilla_likeness::harness::packets::Component::Bundle(items) => Some(items),
                _ => None,
            })
    });
    let contents = contents.unwrap_or_else(|| {
        panic!(
            "fixture: slot 36 bundle lacks bundle_contents: {}",
            held.show()
        )
    });
    assert_eq!(
        contents
            .iter()
            .map(|s| s.name().to_string())
            .collect::<Vec<_>>(),
        vec!["stone".to_string(), "dirt".to_string()],
        "fixture: contents must be [stone, dirt] in template order"
    );
}

/// Throws the held bundle and asserts the exact drop sequence, the empty
/// no-third-drop tail, and client health. `expected` is the ordered list of
/// dropped item names (vanilla `removeOne` order, see each scenario's cites);
/// `mark` scopes the observation window (taken right before the use packet).
async fn assert_throw_sequence(b: &Backend, c: &Client, mark: usize, expected: &[&str], ctx: &str) {
    let rot = {
        let st = c.st();
        st.rotation
    };
    // `handleUseItem` (`ServerGamePacketListenerImpl.java:1634-1664`): the
    // packet yaw/pitch only matter when they differ from the player's
    // rotation; reuse the client's own rotation to avoid a snap packet.
    c.send(out::use_item(0, 0, rot.0, rot.1));
    // Drop schedule (`BundleItem.onUseTick:234-245`, useDuration 200):
    // first onUseTick has ticksRemaining == 200 (drop #1), then drops at
    // ticksRemaining 188, 186, ... (< 190 and even). 12 ticks separate #1
    // and #2; the window below is bounded and well past both.
    let t = b
        .until(
            c,
            20,
            &format!("{ctx}: both thrown items spawned"),
            |st| {
                st.events
                    .iter()
                    .filter(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == vanilla::entity_type("item")))
                    .count()
                    >= 2
            },
        )
        .await;
    // Negative tail with positive evidence: two spawns DID happen, and once
    // the contents are empty `removeOne` returns null (`BundleContents.java:285-289`)
    // so `dropContent` spawns nothing more within the remaining use ticks.
    b.tick(6).await;
    let ev = c.events_since(mark);
    let spawns = item_spawns(&ev);
    assert_eq!(
        spawns.len(),
        2,
        "{ctx}: exactly two item entities may spawn (drops at remaining 200 and 188, \
         wait reached at tick {t}); got {}\n{}",
        spawns.len(),
        fmt_events(&ev)
    );
    for (i, want) in expected.iter().enumerate() {
        let got = data_item(&ev, spawns[i].1)
            .unwrap_or_else(|| panic!("{ctx}: no item metadata for drop {}", spawns[i].1));
        assert_eq!(
            &got.0,
            want,
            "{ctx}: drop #{} must be {want} (got {} x{})",
            i + 1,
            got.0,
            got.1
        );
        assert_eq!(got.1, 1, "{ctx}: drop #{} count", i + 1);
    }
    c.assert_healthy();
}

/// VANILLA: `BundlerInfo.createForPacket().unbundlePacket`
/// (`network/protocol/BundlerInfo.java:22-33`) emits exactly
/// `[delimiter, sub-packets..., delimiter]` for every `ClientboundBundlePacket`
/// and nothing else emits a delimiter; `PacketBundleUnpacker.java:14-28` runs
/// it on every outbound packet; the live bundle type has no wire id
/// (`derive.py:55-56`; `ids.rs` `play_cb::BUNDLE_DELIMITER = 0x00`, no `BUNDLE`).
/// PATH: join → summon cow + pig → `ServerEntity.addPairing`
/// (`server/level/ServerEntity.java:322-328`) sends one bundle per entity.
/// EXPECT: across the whole post-join window the two delimiters of each bundle
/// strictly alternate (open, close, open, close — never nested, never orphan)
/// and each mob's `AddEntity` sits inside a different pair.
/// WHY: each bundle packet expands to exactly two delimiters around its
/// sub-packets; TCP order preserves the sequence; two pairings => exactly four
/// delimiters in alternating order.
/// DETECTS: unpaired/nested delimiters, a delimiter outside a bundle, missing
/// delimiters around a pairing, a pairing bundle whose delimiter pair wraps
/// the wrong mob.
/// LIMITS: the pairing bundle's exact contents are asserted elsewhere
/// (`edge_chunks_track::pairing_bundle`); this scenario owns only the framing
/// invariant. The harness leaves BUNDLE_DELIMITER (zero payload) and e.g.
/// TICKING_STEP undecoded as `Cb::Other`, so no "zero Other ids" assertion is
/// made here; the bundle type's missing wire id is a structural fact
/// (packets.json), asserted by citation, not runtime.
async fn bundle_wire_form_is_delimiter_framed_pairing(b: &Backend) {
    let c = b.join("WireForm").await;
    b.freeze().await;
    b.quiet().await;
    let mark = c.mark();
    let cow = b.summon_mob(&c, "cow", [2.5, 64.0, 0.5]).await;
    let pig = b.summon_mob(&c, "pig", [-2.5, 64.0, 0.5]).await;
    b.until(&c, 10, "both mobs paired", |st| {
        st.entities.contains_key(&cow) && st.entities.contains_key(&pig)
    })
    .await;
    b.tick(1).await;
    let ev = c.events_since(mark);
    let delim = vanilla::play_cb::BUNDLE_DELIMITER;
    let mut open_at: Option<usize> = None;
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (i, e) in ev.iter().enumerate() {
        if e.id != delim {
            continue;
        }
        match open_at {
            None => open_at = Some(i),
            Some(s) => {
                pairs.push((s, i));
                open_at = None;
            }
        }
    }
    assert!(
        open_at.is_none(),
        "delimiters must strictly alternate: an opening delimiter at {} never \
         closed within the window (two pairings => exactly four delimiters):\n{}",
        open_at.map_or(0, |s| s),
        fmt_events(&ev)
    );
    assert_eq!(
        pairs.len(),
        2,
        "cow + pig pairings must produce exactly two delimiter pairs:\n{}",
        fmt_events(&ev)
    );
    for (who, kind_name) in [(cow, "cow"), (pig, "pig")] {
        let idx = ev
            .iter()
            .position(|e| matches!(e.pkt, Cb::AddEntity { id, .. } if id == who))
            .unwrap_or_else(|| panic!("AddEntity for {kind_name} missing"));
        let owners: Vec<&(usize, usize)> =
            pairs.iter().filter(|(s, e)| *s < idx && idx < *e).collect();
        assert_eq!(
            owners.len(),
            1,
            "AddEntity({kind_name}) at {idx} must sit inside exactly one delimiter \
             pair (pairs={pairs:?}):\n{}",
            fmt_events(&ev)
        );
        let (s, e) = owners[0];
        let inner_kinds: Vec<i32> = ev[*s + 1..*e]
            .iter()
            .filter_map(|e| match &e.pkt {
                Cb::AddEntity { kind, .. } => Some(*kind),
                _ => None,
            })
            .collect();
        assert_eq!(
            inner_kinds,
            vec![vanilla::entity_type(kind_name)],
            "the pair wrapping AddEntity({kind_name}) must contain exactly that \
             mob's AddEntity"
        );
    }
    // NOTE: no "zero Cb::Other" assertion here — the harness deliberately
    // leaves zero-payload and complex packets undecoded: BUNDLE_DELIMITER
    // itself (id 0) and TICKING_STEP (0x83) arrive as `Cb::Other` (verified
    // in the stock run of this scenario), and `commands_matrix.rs:43` /
    // `edge_waudit_fn_pack.rs:24-28` / `blocks/util.rs:317` rely on that for
    // PLAYER_CHAT / DISGUISED_CHAT / UPDATE_TAGS / UPDATE_RECIPES /
    // BLOCK_ENTITY_DATA. The "live bundle packet has no wire id" claim is
    // structural (packets.json via derive.py:55-56), not runtime-checkable
    // from the open-ended Other bucket.
    c.assert_healthy();
}

/// VANILLA: selection → first drop. `handleBundleItemSelectedPacket`
/// (`ServerGamePacketListenerImpl.java:595-598`) →
/// `setSelectedBundleItemIndex` (`AbstractContainerMenu.java:371-378`, slot 36
/// in bounds) → `BundleItem.toggleSelectedItem` → `Mutable.toggleSelectedItem`
/// (`BundleContents.java:277-279`: -1 != 1 and 0 <= 1 < 2 => selectedItem = 1).
/// Throw: `LivingEntity.tick:2912-2914` → `updatingUsingItem:3664-3673` →
/// `updateUsingItem:3711-3715` calls `BundleItem.onUseTick` with
/// `getUseItemRemainingTicks()`; first tick remaining == 200 ==
/// `getUseDuration` (`BundleItem.java:247-250`) → `dropContent` →
/// `removeOneItemFromBundle` → `Mutable.removeOne:285-297`: selectedItem 1 is
/// in bounds => removes `items[1]` = dirt, then `toggleSelectedItem(-1)`
/// clears. 12 ticks later (remaining 188 < 190, even) removeOne removes
/// `items[0]` = stone (selection cleared => out of bounds => index 0).
/// PATH: fixture bundle[stone, dirt] slot 36 → SB select_bundle(36, 1) →
/// `out::use_item(0)` → bounded 20-tick wait + 6-tick tail.
/// EXPECT: first spawned item entity carries dirt x1, second stone x1, and no
/// third spawn in the tail (contents empty => `removeOne` null). No container
/// sync for slot 36 after the select packet (toggle path never calls
/// `broadcastChangesOnContainerMenu`, contrast `BundleItem.java:100,117,146,161`).
/// WHY: the drop ORDER is the only server-observable effect of the selection;
/// `selectedItem` itself is not wire-serialized (`BundleContents.java:42-44`).
/// DETECTS: selection ignored (stone first), removeOne always taking index 0,
/// drop schedule off-by-one (190/189 instead of 188), a third spawn, an
/// unsolicited slot resync on selection.
/// LIMITS: drop velocity is random (`createItemStackToDrop`
/// `LivingEntity.java:3690-3706` randomly=true) — only type/order/count are
/// asserted; pickup delay 40 keeps the <= 26-tick window pickup-free.
async fn bundle_throw_drops_selected_item_first(b: &Backend) {
    let c = b.join("ThrowSel").await;
    b.freeze().await;
    give_bundle(b, &c, "ThrowSel").await;
    let mark = c.mark();
    c.send(select_bundle(36, 1));
    b.tick(1).await;
    let ev = c.events_since(mark);
    let synced: Vec<_> = ev
        .iter()
        .filter(|e| match &e.pkt {
            Cb::ContainerSlot {
                window: 0, slot, ..
            } if *slot == 36 => true,
            Cb::ContainerContent { .. } => true,
            _ => false,
        })
        .collect();
    assert!(
        synced.is_empty(),
        "toggleSelectedItem must not broadcast any container sync:\n{}\n{}",
        fmt_events(&ev),
        synced
            .iter()
            .map(|e| format!("{:?}", e.pkt))
            .collect::<Vec<_>>()
            .join(", ")
    );
    assert_throw_sequence(b, &c, mark, &["dirt", "stone"], "selected-first").await;
}

/// VANILLA: default branch. With `selectedItem == -1`
/// (`BundleContents.java:40,58`: NO_SELECTED_ITEM_INDEX / constructor default),
/// `Mutable.removeOne:285-297` takes `indexIsOutsideAllowedBounds(-1)` =>
/// true (`:281-283`: `< 0`) => removeIndex 0. Template order is the fixture's
/// list order (`BundleContents.java:39-41` CODEC = listOf, no reordering on
/// decode), so drops are stone (index 0) then dirt (index 1).
/// PATH: fixture → no select packet → `out::use_item(0)` → bounded wait.
/// EXPECT: first drop stone x1, second dirt x1, no third spawn. This scenario
/// is the positive control proving the throw mechanism itself works, so the
/// selected-first and toggle-off scenarios cannot pass vacuously.
/// DETECTS: broken use/throw path, template-order inversion, phantom drops.
/// LIMITS: as `bundle_throw_drops_selected_item_first`.
async fn bundle_throw_without_selection_drops_template_order(b: &Backend) {
    let c = b.join("ThrowNoSel").await;
    b.freeze().await;
    give_bundle(b, &c, "ThrowNoSel").await;
    let mark = c.mark();
    assert_throw_sequence(b, &c, mark, &["stone", "dirt"], "no-selection").await;
}

/// VANILLA: toggle-off branch. `Mutable.toggleSelectedItem:277-279`:
/// `selectedItem = (current != new && inBounds(new)) ? new : -1`. The second
/// select_bundle(36, 1) has `current == 1 == new` => first clause false =>
/// selectedItem resets to -1, so the throw follows the DEFAULT order
/// (stone first). This distinguishes toggle semantics from "set to index".
/// PATH: fixture → select(36, 1) → select(36, 1) → `out::use_item(0)`.
/// EXPECT: first drop stone x1, second dirt x1, no third spawn.
/// DETECTS: treating re-selection as "set" (would drop dirt first), missing
/// toggle-off branch.
/// LIMITS: as `bundle_throw_drops_selected_item_first`.
async fn bundle_reselect_same_index_toggles_selection_off(b: &Backend) {
    let c = b.join("ThrowToggle").await;
    b.freeze().await;
    give_bundle(b, &c, "ThrowToggle").await;
    let mark = c.mark();
    c.send(select_bundle(36, 1));
    b.tick(1).await;
    c.send(select_bundle(36, 1));
    b.tick(1).await;
    assert_throw_sequence(b, &c, mark, &["stone", "dirt"], "toggle-off").await;
}

bundle_scenario! {
    bundle_wire_form_is_delimiter_framed_pairing, bundle_wire_form_is_delimiter_framed_pairing
}
bundle_scenario! {
    bundle_throw_drops_selected_item_first, bundle_throw_drops_selected_item_first
}
bundle_scenario! {
    bundle_throw_without_selection_drops_template_order, bundle_throw_without_selection_drops_template_order
}
bundle_scenario! {
    bundle_reselect_same_index_toggles_selection_off, bundle_reselect_same_index_toggles_selection_off
}
