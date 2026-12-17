//! `edge_tax_monsters_piglin_core` — the PIGLIN slice scenarios (WAVE 1:
//! piglin + piglin_brute core contracts ONLY; hoglin/zoglin are WAVE 2 and
//! excluded — area doc `entities-edge_tax_monsters_piglin.md` §Wave split).
//!
//! P1 barter (interact gold ingot → offhand SetEquipment slot 1, admire
//! expiry drop swing+ItemEntity, second-ingot refusal), P2 ADMIRING_DISABLED
//! (hit → silent offhand vanish + ingot refusal), P3 zombification matrix
//! (strict >300 boundary 299-vs-300 tick-diff, NoAI/immune negatives,
//! converted sound; the NAUSEA 200 the conversion adds is an oracle gap —
//! UpdateMobEffect never reaches a spectator connection), P4 peaceful
//! create-gate (counter fires, convertTo NULL — never converts), P5
//! retaliation/anger (LOS-agnostic wire-15 aggressive bit +
//! control negative), P6 guarded gold_block break (anger within bbox+16,
//! range + block-tag negatives), P7 repellent item exclusion + food
//! positive, P8/P9 wire pairing (immune 16 / baby 17 / health; brute ends
//! at 16), P10/P11 XP (piglin 5 → Fibonacci {3,1,1} mergeable, brute 20 →
//! {17,3} exact two orbs) + death sounds + /kill no-orb negative.
//! Status: AWAITING VALIDATION (every case; the stock witnesses carry the
//! contract — SmolMC cannot create a piglin at all, see the support mask
//! inventory; the SmolMC side of every scenario fails at the summon
//! precondition with the MISSING FUNCTIONALITY message).
//!
//! All expectations come from `unz/net/minecraft/world/entity/monster/
//! piglin/{AbstractPiglin,Piglin,PiglinBrute,PiglinAi}.java`,
//! `world/entity/{Mob,LivingEntity,Entity,ExperienceOrb}.java`,
//! `world/entity/item/ItemEntity.java`, `world/entity/ai/{Brain}.java`,
//! `world/entity/ai/behavior/StopHoldingItemIfNoLongerAdmiring.java`,
//! `world/entity/ai/sensing/{Sensor,PiglinSpecificSensor}.java`,
//! `server/commands/{SummonCommand,GiveCommand,DamageCommand,KillCommand}.java`,
//! `server/level/ServerLevel.java`, `network/protocol/game/
//! ClientboundSwingAnimationPacket.java`, `world/item/component/
//! SwingAnimation.java`, `sounds/SoundEvents.java` and the tag/loot data
//! under `unz/data/`; citations inline and in the support header.

use super::edge_spawn_support::summon;
use super::edge_tax_monsters_piglin_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP: &str = "TaxPg";

dual!(
    sc_piglin_barter_interact_offhand_admire_expiry_drop_second_refused /
    stock_piglin_barter_interact_offhand_admire_expiry_drop_second_refused =>
        piglin_barter_interact_offhand_admire_expiry_drop_second_refused();
    sc_piglin_admiring_disabled_hit_offhand_vanishes_ingot_refused /
    stock_piglin_admiring_disabled_hit_offhand_vanishes_ingot_refused =>
        piglin_admiring_disabled_hit_offhand_vanishes_ingot_refused();
    sc_piglin_zombification_strict_300_boundary_matrix /
    stock_piglin_zombification_strict_300_boundary_matrix =>
        piglin_zombification_strict_300_boundary_matrix();
    sc_piglin_zombification_peaceful_create_gate_never_converts /
    stock_piglin_zombification_peaceful_create_gate_never_converts =>
        piglin_zombification_peaceful_create_gate_never_converts();
    sc_piglin_retaliation_anger_los_agnostic_wire_flag_control /
    stock_piglin_retaliation_anger_los_agnostic_wire_flag_control =>
        piglin_retaliation_anger_los_agnostic_wire_flag_control();
    sc_piglin_guarded_gold_block_break_angers16_not_beyond /
    stock_piglin_guarded_gold_block_break_angers16_not_beyond =>
        piglin_guarded_gold_block_break_angers16_not_beyond();
    sc_piglin_repellent_item_never_picked_up_food_picked_up /
    stock_piglin_repellent_item_never_picked_up_food_picked_up =>
        piglin_repellent_item_never_picked_up_food_picked_up();
    sc_piglin_wire_pairing_immune16_baby17_health16 /
    stock_piglin_wire_pairing_immune16_baby17_health16 =>
        piglin_wire_pairing_immune16_baby17_health16();
    sc_piglin_brute_wire_pairing_health50_ends_at_16 /
    stock_piglin_brute_wire_pairing_health50_ends_at_16 =>
        piglin_brute_wire_pairing_health50_ends_at_16();
    sc_piglin_player_kill_xp_5_split_death_hurt_kill_negative /
    stock_piglin_player_kill_xp_5_split_death_hurt_kill_negative =>
        piglin_player_kill_xp_5_split_death_hurt_kill_negative();
    sc_piglin_brute_player_kill_xp_17_3_death_sound /
    stock_piglin_brute_player_kill_xp_17_3_death_sound =>
        piglin_brute_player_kill_xp_17_3_death_sound();
);

// ---------------------------------------------------------------------------
// Local helpers (area-local re-implementations — the breeze-slice pattern;
// the shared chain is NOT widened)
// ---------------------------------------------------------------------------

/// `entity.<name>` sounds emitted from the STATIC position `cell`: `Cb::
/// Sound.pos` holds the `floor(pos·8)` wire ints (`ClientboundSoundPacket
/// .java:14,27-28`), so attribution is by (sound id, truncated position)
/// with a 1/8 margin (the breeze-slice `entity_sounds` pattern).
fn entity_sounds(ev: &[Event], name: &str, cell: [f64; 3]) -> Vec<(u64, f32, f32)> {
    let want = vanilla::sound(name);
    let base: [i32; 3] = [
        (cell[0] * 8.0).floor() as i32,
        (cell[1] * 8.0).floor() as i32,
        (cell[2] * 8.0).floor() as i32,
    ];
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Sound {
                sound,
                pos,
                volume,
                pitch,
                ..
            } if *sound == want => {
                let near = (0..3).all(|k| (pos[k] - base[k]).abs() <= 1);
                near.then_some((e.tick, *volume, *pitch))
            }
            _ => None,
        })
        .collect()
}

/// Every wire index ever synced for entity `id` (the B1/P8/P9 no-out-of-chain
/// control — breeze-slice `synced_indices`).
fn synced_indices(ev: &[Event], id: i32) -> Vec<u8> {
    let mut out = Vec::new();
    for e in ev {
        if let Cb::EntityData { id: i, values } = &e.pkt
            && *i == id
        {
            for (idx, _) in values {
                out.push(*idx);
            }
        }
    }
    out
}

/// The zombified piglin paired at `pos`: (AddEntity tick, entity id) —
/// `Mob.convertTo :1338-1361` adds the new entity FIRST (SINGLE conversion
/// then discards the original), so this is the conversion anchor.
fn conv_of(ev: &[Event], pos: [f64; 3]) -> Option<(u64, i32)> {
    let want = vanilla::entity_type("zombified_piglin");
    ev.iter().find_map(|e| match &e.pkt {
        Cb::AddEntity {
            id: i,
            kind: k,
            pos: p,
            ..
        } if *k == want && *p == pos => Some((e.tick, *i)),
        _ => None,
    })
}

/// XP orbs added in `ev`: (tick, id, value) — `ExperienceOrb.DATA_VALUE` is
/// the orb class's FIRST synched accessor: the chain is Entity 0-7, so the
/// orb value syncs at wire index 8 (INT — `ExperienceOrb.java:33,97-99`).
fn orbs(ev: &[Event]) -> Vec<(u64, i32, i32)> {
    let kind = vanilla::entity_type("experience_orb");
    added(ev, kind)
        .into_iter()
        .map(|(t, id, _pos, _vel)| {
            let v = match paired_meta(ev, id, 8) {
                Some(MetaValue::Int(n)) => n,
                other => panic!("orb {id}: no DATA_VALUE (wire 8) in its pairing data: {other:?}"),
            };
            (t, id, v)
        })
        .collect()
}

/// The gold_ingot count in client-inventory menu slot `idx` (after a
/// `refresh_inventory` snapshot — the `edge_fish2_support` read pattern).
fn inv_count(c: &Client, idx: usize) -> i32 {
    let st = c.st();
    match st.inventory.get(idx) {
        Some(s) if s.name() == "gold_ingot" => s.count,
        _ => 0,
    }
}

/// The OFF_HAND swing rows for entity `id` (hand byte 1 —
/// `InteractionHand.java` MAIN 0 / OFF_HAND 1) with their decoded
/// animation (type, duration).
fn offhand_swings(ev: &[Event], id: i32) -> Vec<(u64, i32, i32)> {
    swing_events(ev)
        .into_iter()
        .filter(|(_, eid, hand, ..)| *eid == id && *hand == 1)
        .map(|(t, _, _, ty, dur)| (t, ty, dur))
        .collect()
}

/// `/difficulty <name>` (ids: PEACEFUL 0, EASY 1, NORMAL 2, HARD 3 —
/// `Difficulty.java:14`; the breeze-slice `set_difficulty_normal` pattern).
async fn set_difficulty(b: &Backend, c: &Client, name: &str, id: u8) {
    match b {
        Backend::SmolMc(s) => s.set_difficulty(c, name, id).await,
        Backend::Stock(s) => s.difficulty(name).await,
    }
}

/// The `item` entity kind.
fn item_kind() -> i32 {
    vanilla::entity_type("item")
}

// ---------------------------------------------------------------------------
// P1 — barter: interact gold ingot → offhand slot 1, admire expiry drop,
// second-ingot refusal
// ---------------------------------------------------------------------------

/// VANILLA: `PiglinAi.mobInteract :490-503` — `canAdmire :505-507`
/// (!ADMIRING_DISABLED && !ADMIRING_ITEM && adult && BARTERING_ITEM =
/// GOLD_INGOT `:86`) → `consumeAndReturn(1)` + `holdInOffhand`
/// (`Piglin.java:355-361` → `setItemSlotAndDropWhenKilled(OFFHAND)`, wire
/// slot 1 — `EquipmentSlot.java:14`) + `admireGoldItem` (ADMIRING_ITEM ttl
/// 119, `:756-758`) + SUCCESS. Equipment diff syncs per tick
/// (`LivingEntity.detectEquipmentUpdates :3093-3103` →
/// `handleEquipmentChanges :3181-3194`). Admire expiry: MemorySlot ttl 119
/// set at the interact tick → forgotten at +120 (`Brain.tick :455-460`
/// forgets BEFORE behaviors; the breeze-slice ttl derivation) →
/// `StopHoldingItemIfNoLongerAdmiring` (ADMIRING_ITEM absent + offhand
/// non-empty + no BLOCKS_ATTACKS) → `stopHoldingOffHandItem(true)
/// :305-337`: `setItemInHand(OFF_HAND, EMPTY)` (`:309` — the offhand
/// empties, equipment-synced) + adult + barter currency →
/// `throwItems(body, getBarterResponseItems(body))` (`:314`) — the thrown
/// item is the **BARTER-TABLE ROLL** (`piglin_bartering.json`: 19 weighted
/// entries, total 469 — the ingot is CONSUMED and never returns as an item
/// entity; round-1 stock observed `string ×7`), via NEAREST_VISIBLE_PLAYER
/// → `throwItemsTowardPos :372-384`: OFF_HAND swing (`SwingAnimation.DEFAULT`
/// = WHACK type 1 duration 6 — `SwingAnimation.java:13`; packet 0x7b,
/// `Cb::Other` + raw) + `BehaviorUtils.throwItem :86-103` (ItemEntity at
/// eyeY−0.3, velocity normalize(playerPos+(0,1,0)−pos)·0.3 → NORM exactly
/// 0.3, `setDefaultPickUpDelay`, addFreshEntity) — SAME tick. A SECOND
/// ingot while ADMIRING_ITEM is present → `canAdmire` false → PASS
/// (`:501-502`): nothing consumed, no equipment change.
/// PATH: op 3 blocks east (inside the 3.0 interaction range
/// `ServerGamePacketListenerImpl.handleInteract :2126-2158` and the 16-block
/// sound range); piglin NBT-summoned `{PersistenceRequired:1b}` (adult,
/// empty hands — `SummonCommand.createEntity` finalize=false); `/give` 2
/// gold_ingot; interact (hand MAIN); second interact +2t; observe to the
/// drop band.
/// EXPECT: SetEquipment(slot 1, gold_ingot ×1) ≤5t; second interact → NO
/// further Equipment for the piglin +6t and the inventory count stays 1;
/// EXACTLY ONE OFF_HAND swing (type 1, duration 6) with an `item` AddEntity
/// at the SAME tick in [t_eq+117, t_eq+121] (the ±2 band absorbs the
/// packet-phase vs equipment-sync anchor), stack ∈ BARTER_TABLE with its
/// count range (membership only — never a fixed draw), the offhand EMPTY
/// at [t_drop, t_drop+2] (the setItemInHand(OFF_HAND, EMPTY) diff syncs on
/// the NEXT detectEquipmentUpdates pass — past the swing tick), y ∈
/// (65.2, 65.9) (eyeY−0.3 = 65.49), |v| ∈
/// (0.299, 0.301), v_x > 0 (toward the op).
/// WHY: the 120-t offset is ttl arithmetic (exact); the band covers the one
/// ambiguous tick (interact packet phase vs the aiStep equipment sync); the
/// velocity NORM is the deterministic throw law (direction RNG-free here —
/// the op bearing is fixed east); the response item is a weighted roll —
/// membership + range is the RNG-safe exactness (the dedup rule: the table
/// itself is a loot fixture, never asserted as a draw); the second-ingot
/// refusal is the canAdmire ADMIRING_ITEM negative.
/// DETECTS: a missing/late offhand pairing, a wrong wire slot, admire ttl
/// off by one, a missing swing/ItemEntity/offhand-empty, a response outside
/// the table, a wrong throw norm, the second ingot being consumed while
/// admiring, the ingot returning as the thrown item (wrong branch).
/// LIMITS: the drop x/z cell and the exact direction within +x are
/// throw-physics dependent (band only); the piglin may RE-pick a dropped
/// response after the window (pickupDelay 0, `ItemEntity.java:64` — LOVED
/// responses re-admire, ~+240t, outside every asserted window); WHICH
/// table entry fires is RNG (membership only).
async fn piglin_barter_interact_offhand_admire_expiry_drop_second_refused(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_EAST_3).await;
    let s = summon(b, &a, "piglin", PIGLIN_CELL, "{PersistenceRequired:1b}").await;
    cmd(
        b,
        &a,
        &format!("give {OP} minecraft:gold_ingot 2"),
        "commands.give.success.single",
    )
    .await;
    let m0 = a.mark();
    a.send(out::interact(s.id, 0, PIGLIN_CELL, false));
    let ev = await_event(
        b,
        &a,
        m0,
        5,
        "barter: SetEquipment OFF_HAND gold_ingot",
        |ev| {
            super::edge_spawn_support::equipment(ev, s.id)
                .iter()
                .any(|(slot, name)| *slot == 1 && name == "gold_ingot")
        },
    )
    .await;
    let t_eq = ev
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::Equipment { id, slots } if *id == s.id => Some(e.tick),
            _ => None,
        })
        .expect("the awaited Equipment row");
    // Second ingot while admiring: refused (canAdmire: ADMIRING_ITEM present).
    a.send(out::interact(s.id, 0, PIGLIN_CELL, false));
    let m1 = a.mark();
    steps(b, 6).await;
    let ev2 = a.events_since(m1);
    assert!(
        ev2.iter()
            .all(|e| !matches!(&e.pkt, Cb::Equipment { id, .. } if *id == s.id)),
        "vanilla: a second gold ingot while ADMIRING_ITEM is set must be \
         refused (PiglinAi.canAdmire :505-507):\n{}",
        fmt_events(&ev2)
    );
    b.refresh_inventory(&a).await;
    assert_eq!(
        inv_count(&a, 36),
        1,
        "vanilla: the refused second ingot stays in the op's inventory"
    );
    // Admire expiry: the swing + ItemEntity drop in [t_eq+117, t_eq+121].
    let lo = t_eq + 117;
    let hi = t_eq + 121;
    let ev = await_event(
        b,
        &a,
        m0,
        140,
        "admire expiry: OFF_HAND swing + item drop",
        |ev| {
            let swing = offhand_swings(ev, s.id)
                .into_iter()
                .any(|(t, ..)| (lo..=hi).contains(&t));
            let drop = added(ev, item_kind())
                .into_iter()
                .any(|(t, ..)| (lo..=hi).contains(&t));
            swing && drop
        },
    )
    .await;
    let swings = offhand_swings(&ev, s.id);
    let inband: Vec<_> = swings
        .into_iter()
        .filter(|(t, ..)| (lo..=hi).contains(t))
        .collect();
    assert_eq!(
        inband.len(),
        1,
        "vanilla: EXACTLY one OFF_HAND swing in the admire-expiry band \
         [t_eq+117, t_eq+121] (throwItemsTowardPos :372-384): {inband:?}"
    );
    let (t_drop, ty, dur) = inband[0];
    assert_eq!(
        (ty, dur),
        (1, 6),
        "vanilla: SwingAnimation.DEFAULT = WHACK(1) duration 6 (SwingAnimation.java:13)"
    );
    // The offhand-empty equipment diff (`stopHoldingOffHandItem :309`
    // setItemInHand(OFF_HAND, EMPTY)) syncs on the NEXT
    // detectEquipmentUpdates pass (t_drop+1) — past the swing tick the
    // await_event window closed on. Extend by 2 and re-read.
    steps(b, 2).await;
    let ev = a.events_since(m0);
    let drops = added(&ev, item_kind());
    let (t_item, item_id, pos, vel) = drops
        .iter()
        .find(|(t, ..)| *t == t_drop)
        .copied()
        .expect("the paired item AddEntity");
    assert!(
        (65.2..65.9).contains(&pos[1]),
        "vanilla: the thrown item spawns at eyeY−0.3 = 65.49 (BehaviorUtils.throwItem :87-99): y={}",
        pos[1]
    );
    let norm = (vel[0] * vel[0] + vel[1] * vel[1] + vel[2] * vel[2]).sqrt();
    assert!(
        (0.299..0.301).contains(&norm),
        "vanilla: the throw velocity norm is exactly 0.3 (unit vector · 0.3 \
         componentwise, BehaviorUtils.java:87,99): {vel:?} norm {norm}"
    );
    assert!(
        vel[0] > 0.0,
        "vanilla: the response is thrown toward NEAREST_VISIBLE_PLAYER (east, \
         PiglinAi.throwItems :353-362): {vel:?}"
    );
    let Some(MetaValue::Stack(st)) = paired_meta(&ev, item_id, 8) else {
        panic!(
            "vanilla: the thrown ItemEntity must pair DATA_ITEM(8):\n{}",
            fmt_events(&ev)
        );
    };
    // The thrown item is the BARTER-TABLE ROLL (PiglinAi.java:314
    // `throwItems(body, getBarterResponseItems(body))`) — the ingot was
    // consumed into the offhand at interact time and never returns as an
    // item entity. Membership + the entry's count range only — NEVER a
    // fixed draw (the 19-entry weighted table, total 469).
    let matching: Vec<(&str, i32, i32)> = BARTER_TABLE
        .iter()
        .filter(|(n, ..)| *n == st.name())
        .map(|(n, _, lo, hi)| (*n, *lo, *hi))
        .collect();
    assert!(
        !matching.is_empty(),
        "vanilla: the barter response must be a member of piglin_bartering \
         (19 entries): got {} ×{}:\n{}",
        st.name(),
        st.count,
        fmt_events(&ev)
    );
    assert!(
        matching
            .iter()
            .any(|&(_, lo, hi)| st.count >= lo && st.count <= hi),
        "vanilla: the response count must lie in its table entry's range: \
         {} ×{} vs {matching:?}",
        st.name(),
        st.count
    );
    // The offhand is EMPTIED at the drop tick (`stopHoldingOffHandItem
    // :309` setItemInHand(OFF_HAND, EMPTY) before the throw) — the
    // equipment diff syncs the empty slot on the NEXT detectEquipmentUpdates
    // pass, so the window extends to t_drop+2.
    assert!(
        ev.iter().any(|e| match &e.pkt {
            Cb::Equipment { id, slots } if *id == s.id =>
                slots.iter().any(|(slot, st)| *slot == 1 && st.is_empty())
                    && (t_drop..=t_drop + 2).contains(&e.tick),
            _ => false,
        }),
        "vanilla: the offhand empties with the barter throw (PiglinAi :309):\n{}",
        fmt_events(&ev)
    );
    assert!(
        t_item == t_drop,
        "vanilla: swing and drop share the behavior tick (got {t_drop} vs {t_item})"
    );
}

// ---------------------------------------------------------------------------
// P2 — ADMIRING_DISABLED: hit while admiring → silent offhand vanish +
// second ingot refused
// ---------------------------------------------------------------------------

/// VANILLA: `Piglin.hurtServer :324-338` → `PiglinAi.wasHurtBy :509-543` —
/// offhand non-empty → `stopHoldingOffHandItem(level, body, FALSE)
/// :305-337`: adult + barter currency → the ingot VANISHES (neither the
/// `throwItems` nor the drop branch runs — `:313-321`), so the offhand
/// empties (equipment diff syncs the EMPTY stack —
/// `equipmentHasChanged :3162-3164` includes emptied slots) with NO swing
/// and NO ItemEntity; ADMIRING_ITEM erased, ADMIRING_DISABLED ttl 400 set
/// (`:521`, Player attacker). A later ingot interact → `canAdmire` false
/// (ADMIRING_DISABLED) → PASS: nothing consumed.
/// PATH: op 3 blocks east; piglin NBT-summoned; `/give` 2 gold_ingot;
/// interact (admire starts); `/damage ... 1 minecraft:generic by <op>`
/// (Player attribution is what arms the `:521` branch); interact again.
/// EXPECT: SetEquipment(slot 1 → EMPTY) ≤4t after the hit; NO swing and NO
/// item AddEntity for the piglin within +8t; the second interact leaves the
/// inventory count at 1 and produces no Equipment row (+6t).
/// WHY: the silent vanish is the `throwItems=false` negative of the P1 drop
/// (the two branches are the whole `stopHoldingOffHandItem` contract); the
/// refusal is the ADMIRING_DISABLED negative of the P1 second-ingot refusal
/// (different memory, same predicate).
/// DETECTS: a hit that barter-drops instead of vanishing the ingot, a
/// missing empty-slot equipment sync, a refused ingot that is consumed,
/// ADMIRING_DISABLED not armed.
/// LIMITS: the 400-t ADMIRING_DISABLED expiry itself is not observable here
/// (the window is far shorter); the hit ALSO arms retaliation (P5's subject)
/// — asserted there, not here; the piglin's zombification counter is
/// irrelevant inside this short window.
async fn piglin_admiring_disabled_hit_offhand_vanishes_ingot_refused(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_EAST_3).await;
    let s = summon(b, &a, "piglin", PIGLIN_CELL, "{PersistenceRequired:1b}").await;
    cmd(
        b,
        &a,
        &format!("give {OP} minecraft:gold_ingot 2"),
        "commands.give.success.single",
    )
    .await;
    let m0 = a.mark();
    a.send(out::interact(s.id, 0, PIGLIN_CELL, false));
    let ev = await_event(
        b,
        &a,
        m0,
        5,
        "barter: SetEquipment OFF_HAND gold_ingot",
        |ev| {
            super::edge_spawn_support::equipment(ev, s.id)
                .iter()
                .any(|(slot, name)| *slot == 1 && name == "gold_ingot")
        },
    )
    .await;
    let t_eq = ev
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::Equipment { id, .. } if *id == s.id => Some(e.tick),
            _ => None,
        })
        .expect("the awaited Equipment row");
    // The hit: Player attribution arms the ADMIRING_DISABLED branch.
    let m1 = a.mark();
    cmd(
        b,
        &a,
        &damage_by(OP, "piglin", 1.0),
        "commands.damage.success",
    )
    .await;
    let ev = await_event(
        b,
        &a,
        m1,
        4,
        "hit: OFF_HAND emptied (silent vanish)",
        |ev| {
            ev.iter().any(|e| match &e.pkt {
                Cb::Equipment { id, slots } if *id == s.id => {
                    slots.iter().any(|(slot, st)| *slot == 1 && st.is_empty())
                }
                _ => false,
            })
        },
    )
    .await;
    let t_hit = ev
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::Equipment { id, .. } if *id == s.id => Some(e.tick),
            _ => None,
        })
        .expect("the awaited empty-slot Equipment row");
    steps(b, 8).await;
    let ev2 = a.events_since(m0);
    assert!(
        offhand_swings(&ev2, s.id)
            .into_iter()
            .all(|(t, ..)| t < t_eq || t > t_hit + 8),
        "vanilla: stopHoldingOffHandItem(false) must NOT swing (PiglinAi :305-337)"
    );
    assert!(
        added(&ev2, item_kind()).is_empty(),
        "vanilla: the hit ingot VANISHES — no ItemEntity drop (PiglinAi :313-321)"
    );
    // Second ingot: refused by ADMIRING_DISABLED (ttl 400).
    b.refresh_inventory(&a).await;
    assert_eq!(
        inv_count(&a, 36),
        1,
        "the first interact consumed exactly one"
    );
    a.send(out::interact(s.id, 0, PIGLIN_CELL, false));
    let m2 = a.mark();
    steps(b, 6).await;
    let ev3 = a.events_since(m2);
    assert!(
        ev3.iter()
            .all(|e| !matches!(&e.pkt, Cb::Equipment { id, .. } if *id == s.id)),
        "vanilla: ADMIRING_DISABLED refuses the ingot (canAdmire :505-507)"
    );
    b.refresh_inventory(&a).await;
    assert_eq!(
        inv_count(&a, 36),
        1,
        "vanilla: the refused ingot is NOT consumed (mobInteract :490-503)"
    );
}

// ---------------------------------------------------------------------------
// P3 — zombification: strict >300 boundary matrix + negatives + converted
// sound (the NAUSEA the conversion adds is an oracle gap — see EXPECT)
// ---------------------------------------------------------------------------

/// VANILLA: `AbstractPiglin.customServerAiStep :81-97` — `isConverting()`
/// (`:104-106`: !immune && !NoAI && EnvironmentAttributes.PIGLINS_ZOMBIFY —
/// default TRUE overworld, `attribute/EnvironmentAttributes.java:59`; ONLY
/// `unz/data/minecraft/dimension_type/the_nether.json:11` sets it false) →
/// `++timeInOverworld` (NBT `TimeInOverworld` read `:77`), else reset 0;
/// convert at STRICTLY `> 300` (`:89`, `CONVERSION_TIME = 300` `:28`) →
/// `playConvertedSound` iff difficulty != PEACEFUL (`:90-92`) →
/// `finishConversion` (`:108-112`): NAUSEA 200 amp 0 on the converted
/// entity + `Mob.convertTo :1338-1361` — AddEntity(ZOMBIFIED_PIGLIN) FIRST,
/// then SINGLE discards the original (RemoveEntity). `Mob.isEffectiveAi
/// :1417-1419` excludes NoAI from `customServerAiStep` (via
/// `LivingEntity.aiStep :3261`) → the NoAI piglin's counter never moves.
/// PATH: four NBT-summons on normal: A `{TimeInOverworld:299}`, B
/// `{...:300}`, NoAI `{NoAI:1b,...:300}`, immune
/// `{IsImmuneToZombification:1b,...:300}`; observer 6 blocks east of A
/// (sound range). The two counter variants pin the threshold WITHOUT
/// knowing the first-AI-tick offset: B (300) converts on its first AI tick,
/// A (299) on its second → tick(A) − tick(B) == 1 exactly.
/// EXPECT: both A and B convert (zombified AddEntity at their cells +
/// RemoveEntity of the original); tick diff EXACTLY 1 with B first;
/// EXACTLY TWO `entity.piglin.converted_to_zombified` sounds, pitch ∈
/// (0.8, 1.2) (adult `getVoicePitch`, `LivingEntity.java:2457-2459`); the
/// NoAI and immune piglins NEVER convert within [summon, t_A+8]. The
/// NAUSEA 200/0 the conversion adds is NOT wire-observable for a mob
/// (oracle gap — `ServerPlayer.java:1850-1853`).
/// WHY: the 299-vs-300 pair is the strict-threshold probe (a `>= 300`
/// implementation would convert B and A on the SAME tick; a `> 301` would
/// shift both); the tick-diff assertion is offset-free; the negatives
/// isolate the `isConverting()` guard's two server-side flags.
/// DETECTS: an off-by-one threshold, a counter that resets wrongly, a
/// NoAI piglin that still counts, an immune piglin that converts, a
/// missing/misordered conversion pair, a missing converted sound.
/// LIMITS: the absolute conversion ticks are anchor-free by design (the
/// first-AI-tick offset after an NBT summon is not pinned); the peaceful
/// SOUND gate is P4's subject; the nether dimension gate
/// (`the_nether.json:11` piglins_zombify:false) is EXCLUDED — the harness
/// joins the overworld flat world and has no dimension-switch fixture
/// (citation in the support header's exclusion list).
async fn piglin_zombification_strict_300_boundary_matrix(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_Z).await;
    // The mark PRECEDES the summons: A (counter 299) converts on its second
    // AI tick — while the B/NoAI/immune summons are still landing — and the
    // assertions are order-free (tick differences + set membership).
    let m0 = a.mark();
    let sa = summon(
        b,
        &a,
        "piglin",
        PIGLIN_Z_A,
        "{PersistenceRequired:1b,TimeInOverworld:299}",
    )
    .await;
    let sb = summon(
        b,
        &a,
        "piglin",
        PIGLIN_Z_B,
        "{PersistenceRequired:1b,TimeInOverworld:300}",
    )
    .await;
    let sn = summon(
        b,
        &a,
        "piglin",
        PIGLIN_Z_NOAI,
        "{PersistenceRequired:1b,NoAI:1b,TimeInOverworld:300}",
    )
    .await;
    let si = summon(
        b,
        &a,
        "piglin",
        PIGLIN_Z_IMMUNE,
        "{PersistenceRequired:1b,IsImmuneToZombification:1b,TimeInOverworld:300}",
    )
    .await;
    let ev = await_event(b, &a, m0, 16, "A and B both convert (strict >300)", |ev| {
        conv_of(ev, PIGLIN_Z_A).is_some() && conv_of(ev, PIGLIN_Z_B).is_some()
    })
    .await;
    let (ta, _za) = conv_of(&ev, PIGLIN_Z_A).expect("A's zombified AddEntity");
    let (tb, _zb) = conv_of(&ev, PIGLIN_Z_B).expect("B's zombified AddEntity");
    assert!(
        tb + 1 == ta,
        "vanilla: 299-vs-300 pin the STRICT >300 threshold — B (300→301) \
         converts one tick BEFORE A (299→300→301): tb={tb} ta={ta} \
         (AbstractPiglin.java:89)"
    );
    assert!(
        removed_at(&ev, sa.id).is_some() && removed_at(&ev, sb.id).is_some(),
        "vanilla: ConversionType.SINGLE discards the original piglins \
         (Mob.convertTo :1353-1357)"
    );
    // NAUSEA 200 amp 0 is added to the converted entity
    // (`AbstractPiglin.finishConversion :108-112`) but is NOT wire-observable
    // for a mob: UpdateMobEffect goes only to the affected entity's OWN
    // connection (`ServerPlayer.onEffectAdded :1850-1853`;
    // `LivingEntity.onEffectAdded :1120-1126` sends to player PASSENGERS
    // only) — oracle gap, cited in the area doc.
    let conv_sounds = sounds_named(&ev, "entity.piglin.converted_to_zombified");
    assert_eq!(
        conv_sounds.len(),
        2,
        "vanilla: exactly two converted sounds (A and B; the NoAI/immune \
         piglins never convert — AbstractPiglin.java:90-92)"
    );
    for (_, pkt) in &conv_sounds {
        if let Cb::Sound { volume, pitch, .. } = pkt {
            assert!(
                (*pitch > 0.8 && *pitch < 1.2) && *volume == 1.0,
                "vanilla: adult voice pitch band (0.8, 1.2), volume 1.0 \
                 (LivingEntity.java:2457-2459, :1561-1566): v={volume} p={pitch}"
            );
        }
    }
    // Negatives: the NoAI and immune piglins must NOT convert in the
    // window that already contains BOTH positive conversions + 8 ticks.
    steps(b, 8).await;
    let ev = a.events_since(m0);
    for (id, pos, why) in [
        (
            sn.id,
            PIGLIN_Z_NOAI,
            "NoAI: isConverting() false → counter RESETS (AbstractPiglin.java:86-87,104-106; Mob.isEffectiveAi :1417-1419)",
        ),
        (
            si.id,
            PIGLIN_Z_IMMUNE,
            "IsImmuneToZombification:1b → isConverting() false (AbstractPiglin.java:76,104-106)",
        ),
    ] {
        assert!(
            conv_of(&ev, pos).is_none(),
            "vanilla: {why} — no zombified piglin may appear at {pos:?}"
        );
        assert!(
            removed_at(&ev, id).is_none(),
            "vanilla: {why} — piglin {id} must survive the window"
        );
    }
}

// ---------------------------------------------------------------------------
// P4 — zombification on PEACEFUL: the create gate BLOCKS it — the counter
// fires but convertTo gets NULL (ZOMBIFIED_PIGLIN is notInPeaceful)
// ---------------------------------------------------------------------------

/// VANILLA: the counter and `finishConversion` are NOT difficulty-gated
/// (`AbstractPiglin.customServerAiStep :81-97` — ONLY the sound is, :90-92),
/// but the conversion itself dies ONE LAYER DEEPER: `finishConversion
/// :108-112` → `Mob.convertTo :1338-1346` → `EntityType.create(level,
/// reason) :290-291` → `create(level, EntitySpawnRequest(reason, false))
/// :294-296` — `ignoreChecks=false` → `canSpawn(level) :286-288` =
/// `isAllowedInPeaceful() || difficulty != PEACEFUL`. ZOMBIFIED_PIGLIN HAS
/// `.notInPeaceful()` (`EntityTypes.java:353`) → on PEACEFUL canSpawn=false
/// → **create returns NULL** → convertTo `:1344-1346` returns null BEFORE
/// addFreshEntity/discard → the piglin SURVIVES and NOTHING reaches the
/// wire. The counter stays >300 and `isConverting()` stays true →
/// finishConversion retries every tick (silent forever). The piglin itself
/// IS summonable on peaceful (`SummonCommand.java:55-56` keys on
/// isAllowedInPeaceful; PIGLIN is allowed — `EntityTypes.java:289`).
/// ROUND-1 EVIDENCE: the peaceful witness saw no pair in 12t; a 60t probe
/// stayed silent (piglin alive + AI-active at t84 —
/// `scratchpad/entities/logs/probe-p4-60t.log`), while the SAME fixture on
/// NORMAL converted (`probe-p4-normal60t.log` — only the SILENT assert
/// failed there, proving the pair fires off-peaceful).
/// PATH: `/difficulty peaceful` FIRST (no race with the 299-counter), then
/// NBT-summon `{PersistenceRequired:1b,TimeInOverworld:299}`; observer 6
/// blocks east.
/// EXPECT: within 60t: the piglin AddEntity + ≥1 EntityMotion/MoveEntity
/// (the world ticked it — the counter path executed); ZERO zombified_piglin
/// AddEntity; ZERO RemoveEntity of the piglin; ZERO
/// `entity.piglin.converted_to_zombified` sounds.
/// WHY: the peaceful row is the EXACT INVERSE of P3's pair (null vs
/// conversion) — P3 pins the positive path (default difficulty), this pins
/// the create-gate's difficulty sensitivity. The "it ticked" row is what
/// separates "the gate blocked the conversion" from "the AI never ran" —
/// without it the absence asserts would pass vacuously on a frozen world.
/// DETECTS: a conversion leaking on peaceful (wrong canSpawn/notInPeaceful
/// flag), a converted sound leaking on peaceful, the piglin being removed
/// on peaceful (misapplied discard), a peaceful piglin summon wrongly
/// refused, and — via the motion row — a frozen world passing vacuously.
/// LIMITS: the every-tick retry is a server-side loop (no wire observable
/// beyond continued silence); the window is bounded at 60t — the probe
/// showed the silence stable far past the 2-tick counter horizon; the
/// normal-difficulty CONTROL is P3 + the round-2 probe, not a second
/// witness in this row.
async fn piglin_zombification_peaceful_create_gate_never_converts(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_Z).await;
    set_difficulty(b, &a, "peaceful", 0u8).await;
    steps(b, 3).await; // drain the difficulty reply before the next mark
    let m0 = a.mark();
    let s = summon(
        b,
        &a,
        "piglin",
        PIGLIN_Z_A,
        "{PersistenceRequired:1b,TimeInOverworld:299}",
    )
    .await;
    steps(b, 60).await;
    let ev = a.events_since(m0);
    // Precondition: the summon landed and the world ticked the piglin —
    // the counter path (customServerAiStep) executes only then.
    assert!(
        ev.iter()
            .any(|e| matches!(&e.pkt, Cb::AddEntity { id, kind, .. }
            if *id == s.id && *kind == vanilla::entity_type("piglin"))),
        "vanilla: the peaceful piglin summon must land (piglin IS allowed \
         in peaceful — EntityTypes.java:289):\n{}",
        fmt_events(&ev)
    );
    assert!(
        ev.iter()
            .any(|e| matches!(&e.pkt, Cb::EntityMotion { id, .. } | Cb::MoveEntity { id, .. } if *id == s.id)),
        "vanilla: the piglin must TICK inside the window — otherwise the \
         absence asserts pass vacuously:\n{}",
        fmt_events(&ev)
    );
    // The create gate: no zombified piglin, ever, within the window.
    assert!(
        conv_of(&ev, PIGLIN_Z_A).is_none(),
        "vanilla: PEACEFUL blocks the conversion at EntityType.create \
         (canSpawn :286-288 — ZOMBIFIED_PIGLIN notInPeaceful, \
         EntityTypes.java:353) → convertTo returns null (Mob.java:1344) — \
         no zombified AddEntity within 60t:\n{}",
        fmt_events(&ev)
    );
    // convertTo aborted at the null create (:1344-1346) BEFORE the
    // addFreshEntity/discard rows (:1348-1357) → the piglin survives.
    assert!(
        removed_at(&ev, s.id).is_none(),
        "vanilla: the piglin survives peaceful — convertTo aborted at the \
         null create, never reaching the SINGLE discard:\n{}",
        fmt_events(&ev)
    );
    assert!(
        sounds_named(&ev, "entity.piglin.converted_to_zombified").is_empty(),
        "vanilla: no converted sound — playConvertedSound is peaceful-gated \
         (AbstractPiglin.java:90-92) AND no conversion ever completed:\n{}",
        fmt_events(&ev)
    );
}

// ---------------------------------------------------------------------------
// P5 — retaliation: hit → LOS-agnostic anger (wire-15 aggressive bit +
// PIGLIN_ANGRY) with a blocked-LOS control negative
// ---------------------------------------------------------------------------

/// VANILLA: `Piglin.hurtServer :324-338` → `PiglinAi.wasHurtBy :509-543`
/// (non-Piglin attacker) → adult → `maybeRetaliate :545-560`:
/// !AVOID activity && `Sensor.isEntityAttackableIgnoringLineOfSight`
/// (`Sensor.java:76-78` — range = FOLLOW_RANGE 16, NO LOS) →
/// `setAngerTarget :635-648` (ANGRY_AT ttl 600) → the brain's target
/// selector (`PiglinAi.createBrain :141,:153` via
/// `findNearestValidAttackTarget :443-473` — the ANGRY_AT branch is
/// LOS-IGNORING) sets ATTACK_TARGET → `updateActivity :196-220`:
/// `body.setAggressive(hasMemoryValue(ATTACK_TARGET))` (wire 15 bit 2 —
/// `Mob.java:1436-1438`) + FIGHT activity change → PIGLIN_ANGRY
/// (`getSoundForActivity :568-570` — FIGHT first).
/// PATH: op 6 blocks east at OP_EAST_6; a stone wall column (x = 13,
/// y 64..66, z 7..12) blocks the LOS of BOTH piglins (damaged at
/// PIGLIN_CELL z = 10.5 — ray crosses x = 13 at z = 10.5; control at
/// PIGLIN_CTRL z = 7.5 — crosses at z = 8.75); `/damage @e[type=
/// minecraft:piglin,limit=1,sort=nearest] 1 minecraft:generic by <op>`
/// (the op is nearer the damaged piglin: 6.0 vs 6.71).
/// EXPECT: within +8t the damaged piglin syncs wire 15 with the aggressive
/// bit (4) and emits `entity.piglin.angry` near its cell (pitch ∈ (0.8,
/// 1.2)); the control piglin NEVER syncs wire 15 and NO angry sound plays
/// near its cell.
/// WHY: the wall makes the anger provably LOS-AGNOSTIC (a LOS-requiring
/// implementation leaves BOTH piglins calm); the control piglin is the
/// fresh-AI negative (no memory → no flag → no sound); `sort=nearest` pins
/// the victim deterministically (6.0 < 6.71).
/// DETECTS: retaliation gated on LOS, a missing aggressive-bit sync, a
/// missing activity sound, anger leaking to an untouched piglin.
/// LIMITS: the 600-t ANGRY_AT expiry is not observed (window far shorter);
/// UNIVERSAL_ANGER (gamerule default FALSE — `GameRules.java:82`) is
/// excluded (its observable — the same flag/sound — is identical to the
/// normal path; a distinguishing row needs a second targetable player);
/// pursuit movement around the wall is stochastic (not asserted).
async fn piglin_retaliation_anger_los_agnostic_wire_flag_control(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_EAST_6).await;
    // The LOS wall: x = 13, z 7..12, y 64..66 (both piglin→op rays cross it).
    for z in 7..=12 {
        for y in 64..=66 {
            b.set_block([13, y, z], "stone", &[]).await;
        }
    }
    // DRAIN: setblock waits on the CONSOLE line, but its broadcast
    // admin-chat reply (`commands.setblock.success`) flushes on the
    // packet stream separately — the LAST wall block's chat can land in
    // the NEXT command's reply window (round-6 residual: it leaked into
    // the summon's and broke the reply-key check). quiet() waits until
    // no client has received a packet for 150 ms — the stale chat is
    // delivered before the mark.
    b.quiet().await;
    let sd = summon(b, &a, "piglin", PIGLIN_CELL, "{PersistenceRequired:1b}").await;
    let sc = summon(b, &a, "piglin", PIGLIN_CTRL, "{PersistenceRequired:1b}").await;
    let m0 = a.mark();
    cmd(
        b,
        &a,
        &format!(
            "damage @e[type=minecraft:piglin,limit=1,sort=nearest] 1 minecraft:generic by {OP}"
        ),
        "commands.damage.success",
    )
    .await;
    let ev = await_event(b, &a, m0, 8, "retaliation: wire-15 aggressive bit", |ev| {
        matches!(
            ev.iter().find_map(|e| match &e.pkt {
                Cb::EntityData { id, values } if *id == sd.id => {
                    values.iter().find(|(k, _)| *k == 15).map(|(_, v)| v.clone())
                }
                _ => None,
            }),
            Some(MetaValue::Byte(flag)) if flag & FLAG_AGGRESSIVE != 0
        )
    })
    .await;
    let _t_angry = ev.iter().find_map(|e| match &e.pkt {
        Cb::EntityData { id, values } if *id == sd.id => {
            values.iter().find(|(k, _)| *k == 15).map(|(_, _)| e.tick)
        }
        _ => None,
    });
    assert!(
        !entity_sounds(&ev, "entity.piglin.angry", PIGLIN_CELL).is_empty(),
        "vanilla: the FIGHT activity change plays PIGLIN_ANGRY (PiglinAi :196-220, :568-570)"
    );
    let (_, vol, pitch) = entity_sounds(&ev, "entity.piglin.angry", PIGLIN_CELL)[0];
    assert!(
        pitch > 0.8 && pitch < 1.2 && vol == 1.0,
        "vanilla: adult pitch band (0.8, 1.2), volume 1.0 (LivingEntity.java:2457-2459)"
    );
    // Control: the untouched piglin keeps its LOS blocked AND has no anger
    // memory → wire 15 never syncs, no angry sound near its cell.
    steps(b, 8).await;
    let ev = a.events_since(m0);
    assert!(
        !ev.iter()
            .any(|e| matches!(&e.pkt, Cb::EntityData { id, .. } if *id == sc.id)),
        "vanilla: the blocked-LOS control piglin never syncs ANY entity \
         data (no ATTACK_TARGET → no aggressive bit, PiglinAi :210)"
    );
    assert!(
        entity_sounds(&ev, "entity.piglin.angry", PIGLIN_CTRL).is_empty(),
        "vanilla: no angry sound from the control piglin"
    );
}

// ---------------------------------------------------------------------------
// P6 — guarded_by_piglins: breaking a gold block angers nearby IDLE
// piglins within bbox+16 (LOS-agnostic), not beyond
// ---------------------------------------------------------------------------

/// Survival `player_action` break (the corpus-proven drops-slice shape):
/// START → quiet → `tick_bulk(20)` → STOP → quiet. Diamond pickaxe on
/// hardness ≤3 reaches progress ≥ 0.7 well inside 20 ticks.
async fn survival_break(b: &Backend, a: &Client, pos: [i32; 3], seq: i32) {
    a.send(out::player_action(out::START_DESTROY_BLOCK, pos, 1, seq));
    b.quiet().await;
    b.tick_bulk(20).await;
    a.send(out::player_action(out::STOP_DESTROY_BLOCK, pos, 1, seq + 1));
    b.quiet().await;
}

/// True if entity `id` synced the wire-15 aggressive bit in `ev`.
fn synced_aggressive(ev: &[Event], id: i32) -> bool {
    ev.iter().any(|e| match &e.pkt {
        Cb::EntityData { id: i, values } if *i == id => values
            .iter()
            .any(|(k, v)| *k == 15 && matches!(v, MetaValue::Byte(f) if f & FLAG_AGGRESSIVE != 0)),
        _ => false,
    })
}

/// VANILLA: survival mining — `ServerPlayerGameMode.handleBlockBreakAction
/// :175-260` (START arms progress, STOP with progress ≥ 0.7 destroys:
/// `destroyAndAck :288-296` → `destroyBlock :298+`) → `Block.playerWillDestroy
/// :504-512`: state in
/// `unz/data/minecraft/tags/block/guarded_by_piglins.json` (gold_block,
/// chest, barrel, ...) on a ServerLevel → `PiglinAi.angerNearbyPiglins
/// (level, player, FALSE)` (`:475-488`): every piglin whose bbox lies in
/// the player bbox INFLATE 16 AND `isIdle` gets `setAngerTarget(player)` —
/// LOS OPTIONAL (the `false` argument: the LOS-agnostic variant; the
/// chest-open variant passes `true` and is excluded — not cheap to
/// fixture). The anger hook is drop-independent (`playerWillDestroy`
/// precedes any drop logic) — `block_drops false` is safe.
/// PATH: op adjacent to a gold_block at (30, 64, 20) holding a DIAMOND
/// PICKAXE (slot 0 via the drops-slice `inventory` helper);
/// `gamerule block_drops false`; the guarded piglin at (25.5, 20.5) is
/// SEALED in a 3×3×3 stone shell (interior x=25, z=20, y 64..65) — NO line
/// of sight to the player (an idle adult piglin otherwise targets any
/// player it can see, confounding the calm rows); a far piglin at (55.5,
/// 20.5) — 24 blocks east, OUTSIDE both the inflate-16 anger box (player
/// bbox x ∈ [31.2, 31.8] + 16 → x ≤ 47.8) AND the 16-block sight range.
/// TWO phases, each START → quiet → `tick_bulk(20)` (diamond on hardness
/// ≤3 reaches progress ≥ 0.7 inside 20 ticks) → STOP → quiet: PHASE 1
/// breaks the STONE control block at (30, 64, 15) (NOT guarded); PHASE 2
/// breaks the GOLD block (guarded).
/// EXPECT: PHASE 1 — the stone block itself breaks (BlockUpdate air at
/// STONE_BLOCK_POS — anti-vacuity proof the 20-t window reached 0.7);
/// the sealed guarded + far piglins NEVER sync wire 15 and emit no angry
/// sound (stone is not in the tag → no hook). PHASE 2 —
/// the gold block breaks (BlockUpdate air); the SEALED guarded piglin
/// syncs the wire-15 aggressive bit + PIGLIN_ANGRY ≤12t after the break
/// (the hook is LOS-agnostic — `setAngerTarget` uses
/// `isEntityAttackableIgnoringLineOfSight`, Sensor.java:76-78 — so the
/// seal cannot mask it); the far piglin never syncs wire 15 (out of range).
/// WHY: the tag discrimination (stone calm vs gold anger) rides on ONE
/// sealed entity — robust against the sight-hostility confound — and the
/// seal doubles as the LOS-agnosticism proof; the far piglin pins the RANGE
/// boundary. SURVIVAL mining is the corpus-proven `player_action` form
/// (the edge_drops_xpsrc stock witnesses); the creative instant-destroy
/// path produced NO BlockUpdate/anger in two stock probes despite
/// `game_mode=Some(1)` (probe-p6-r2.log, probe-p6-quiet.log) — recorded as
/// an unresolved harness/stock gap, the survival form asserts the same
/// vanilla hook.
/// DETECTS: a missing playerWillDestroy hook, an anger range off by the
/// bbox inflation, a guarded tag miss (stone behaving like gold), the
/// hook NOT being LOS-agnostic (a sealed piglin failing to anger).
/// LIMITS: `block_drops false` suppresses drops entirely (no drop
/// assertion — dedup: block-drops area); the 600-t anger expiry is
/// unobserved; the chest-open LOS-true variant is excluded (citation in
/// the support header's exclusion list); the creative-path silence is a
/// recorded gap, not a vanilla claim.
async fn piglin_guarded_gold_block_break_angers16_not_beyond(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_GUARD).await;
    steps(b, 2).await;
    b.set_block(GOLD_BLOCK_POS, "gold_block", &[]).await;
    b.set_block(STONE_BLOCK_POS, "stone", &[]).await;
    // SEAL the guarded piglin at (25.5, 64, 20.5): a 3×3×3 stone shell
    // (interior x∈{25}, z∈{20}, y∈{64,65}) leaves NO line of sight to the
    // player at (31.5, 20.5) — an idle adult piglin otherwise targets any
    // player it can see (sight hostility would confound the calm rows).
    // The guarded anger hook is LOS-AGNOSTIC (`setAngerTarget` uses
    // `Sensor.isEntityAttackableIgnoringLineOfSight`, Sensor.java:76-78),
    // so a sealed piglin within bbox+16 STILL angers on the gold break —
    // the enclosure both removes the confound AND proves LOS-agnosticism.
    for x in 24..=26 {
        for z in 19..=21 {
            for y in 64..=66 {
                let interior = x == 25 && z == 20 && (y == 64 || y == 65);
                if !interior {
                    b.set_block([x, y, z], "stone", &[]).await;
                }
            }
        }
    }
    // DRAIN (P5's wall race, same pattern): the LAST shell block's
    // broadcast admin-chat reply can flush into the next command's
    // reply window — quiet() until packet receipt settles (150 ms).
    b.quiet().await;
    let sg = summon(b, &a, "piglin", PIGLIN_GUARDED, "{PersistenceRequired:1b}").await;
    let sf = summon(
        b,
        &a,
        "piglin",
        PIGLIN_GUARD_FAR,
        "{PersistenceRequired:1b}",
    )
    .await;
    let air = vanilla::default_state("air");
    // SURVIVAL mining — the proven drops-slice form (its stock witnesses
    // are the corpus-validated `player_action` shape). The creative
    // instant-destroy path produced NO BlockUpdate/anger in two stock
    // probes despite game_mode=Some(1) (probe-p6-r2.log,
    // probe-p6-quiet.log); survival mining is mode-independent for the
    // anger contract (`Block.playerWillDestroy :504-512` fires on ANY
    // destruction). `block_drops false` keeps the broken gold_block from
    // spawning an item the LOVED piglin could pick up mid-window.
    cmd(b, &a, "gamerule block_drops false", "commands.gamerule.set").await;
    super::edge_drops_support::inventory(b, &a, OP, &[(0, "diamond_pickaxe", 1)]).await;
    // PHASE 1 — TAG control: break the STONE control block. Stone is NOT
    // in #minecraft:guarded_by_piglins → `Block.playerWillDestroy :504-512`
    // does NOT fire `angerNearbyPiglins` → the SEALED guarded piglin (no
    // sight confound) stays calm and no angry sound fires. The same sealed
    // piglin DOES anger on the phase-2 gold break — together they pin the
    // tag discrimination on one entity (the hook is LOS-agnostic, so the
    // seal cannot mask it).
    let m0 = a.mark();
    survival_break(b, &a, STONE_BLOCK_POS, 1).await;
    steps(b, 12).await;
    let ev = a.events_since(m0);
    // Anti-vacuity: the stone must ACTUALLY have broken — without this,
    // the negatives below pass vacuously if the 20-t mining window never
    // reached 0.7 progress (hardness 3, diamond ≈ 0.09/tick).
    assert!(
        ev.iter().any(|e| match &e.pkt {
            Cb::BlockUpdate { pos, state } if *pos == STONE_BLOCK_POS => *state == air,
            _ => false,
        }),
        "vanilla: the phase-1 stone break must produce the BlockUpdate air row \
         (the stone really broke — anti-vacuity)\n{}",
        fmt_events(&ev)
    );
    for (id, cell, why) in [
        (sg.id, PIGLIN_GUARDED, "sealed guarded"),
        (sf.id, PIGLIN_GUARD_FAR, "far"),
    ] {
        assert!(
            !synced_aggressive(&ev, id),
            "vanilla: breaking a NON-guarded stone must not anger {why} piglin {id}\n{}",
            fmt_events(&ev)
        );
        assert!(
            entity_sounds(&ev, "entity.piglin.angry", cell).is_empty(),
            "vanilla: no angry sound from {why} piglin {id} on the stone break"
        );
    }
    // PHASE 2 — HOOK + RANGE: break the GOLD block (guarded). The guarded
    // piglin (LOS-blocked by the wall, still within bbox+16) syncs wire 15
    // + PIGLIN_ANGRY; the far piglin (24 blocks east, OUTSIDE the inflate
    // box) stays calm.
    let m1 = a.mark();
    survival_break(b, &a, GOLD_BLOCK_POS, 3).await;
    let ev = await_event(
        b,
        &a,
        m1,
        12,
        "guarded anger: wire-15 aggressive bit",
        |ev| synced_aggressive(ev, sg.id),
    )
    .await;
    assert!(
        ev.iter().any(|e| match &e.pkt {
            Cb::BlockUpdate { pos, state } if *pos == GOLD_BLOCK_POS => *state == air,
            _ => false,
        }),
        "vanilla: the survival break must produce the BlockUpdate air row\n{}",
        fmt_events(&ev)
    );
    assert!(
        !entity_sounds(&ev, "entity.piglin.angry", PIGLIN_GUARDED).is_empty(),
        "vanilla: the FIGHT activity change plays PIGLIN_ANGRY (PiglinAi :196-220)"
    );
    steps(b, 6).await;
    let ev = a.events_since(m1);
    assert!(
        !synced_aggressive(&ev, sf.id),
        "vanilla: 24 blocks east — OUTSIDE the player-bbox inflate 16 \
         (PiglinAi.angerNearbyPiglins :475-488) — the far piglin must stay calm\n{}",
        fmt_events(&ev)
    );
    assert!(
        entity_sounds(&ev, "entity.piglin.angry", PIGLIN_GUARD_FAR).is_empty(),
        "vanilla: no angry sound from the far piglin on the gold break"
    );
}

// ---------------------------------------------------------------------------
// P7 — repellent item exclusion + food positive control
// ---------------------------------------------------------------------------

/// VANILLA: `Mob.aiStep` pickup scan → `Piglin.wantsToPickUp` ANDs the rule
/// + the flag + `PiglinAi.wantsToPickup :397-411`: `itemStack.is(ItemTags
/// .PIGLIN_REPELLENTS)` (ITEM tag `unz/data/minecraft/tags/item/
/// piglin_repellents.json` = soul_torch, soul_lantern, soul_campfire) →
/// NEVER picked up; food (`piglin_food.json`: porkchop, cooked_porkchop)
/// when `!hasEatenRecently` → `pickUpItem :256-282`: `take(itemEntity, 1)`
/// (TakeItemEntity) + `removeOneItemFromItemEntity` (discard →
/// RemoveEntity) + `eat` (ATE_RECENTLY 200, `:734-736` — brain-internal,
/// no wire row) — NOT equipped (the food branch precedes the equip branch).
/// PATH: piglin NBT-summoned (CanPickUpLoot defaults TRUE —
/// `AbstractPiglin.java:75`); `/summon minecraft:item` with
/// `{Item:{id:'minecraft:soul_lantern',Count:1b}}` 1 block EAST and
/// `{Item:{id:'minecraft:porkchop',Count:1b}}` 1 block WEST — both INSIDE
/// the pickup scan box (piglin bbox inflate by `ITEM_PICKUP_REACH =
/// (1,0,1)`, Mob.java:108, scan `Mob.aiStep :519-520`; a 2-block layout
/// lies OUTSIDE the box and is never even attempted — round-2 failure).
/// The player stands 25 blocks away — OUTSIDE the 16-block sight range
/// (an idle adult piglin targets any player it can SEE, the P6
/// sight-hostility confound; round-2 showed the close player being
/// melee'd instead). pickupDelay 0 (`ItemEntity.java:64`; finalize=false
/// keeps it).
/// EXPECT: the porkchop is taken (exactly one TakeItemEntity, collector =
/// piglin, amount 1) + discarded ≤40t, with NO SetEquipment for the piglin
/// (food is eaten, not equipped); the soul lantern is NEVER taken and
/// NEVER removed in the same window (repellent negative).
/// WHY: the two items differ ONLY in the wantsToPickup tag branch — a
/// positive+negative pair on one fixture; the food branch's no-equip shape
/// is the `pickUpItem :273-279` ordering contract.
/// DETECTS: a repellent item being picked up, food not taken, food being
/// equipped instead of eaten, the pickup scan gated wrongly.
/// LIMITS: the BLOCK-sensor repellent (soul lantern ITEM placed as a block,
/// Manhattan 8/4 — `PiglinSpecificSensor.java:106-114`) is excluded: its
/// consequence is a brain-internal WALK_TARGET (pathfinding-stochastic, no
/// exact wire row — support-header exclusion); the ATE_RECENTLY 200-t
/// memory is not wire-observable here; the piglin's walk to the item is
/// stochastic within the window.
async fn piglin_repellent_item_never_picked_up_food_picked_up(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_REP).await;
    // Fixture preconditions: the DATA_ITEM(8) stacks pair the right items.
    // The mark PRECEDES the summons (the pairing EntityData rows land with
    // the AddEntity flush); the pickup window absorbs the summon ticks.
    let m0 = a.mark();
    let p = summon(b, &a, "piglin", PIGLIN_REP, "{PersistenceRequired:1b}").await;
    let lantern = summon(
        b,
        &a,
        "item",
        LANTERN_ITEM_CELL,
        "{Item:{id:'minecraft:soul_lantern',Count:1b}}",
    )
    .await;
    let pork = summon(
        b,
        &a,
        "item",
        PORKCHOP_ITEM_CELL,
        "{Item:{id:'minecraft:porkchop',Count:1b}}",
    )
    .await;
    let ev = a.events_since(m0);
    for (s, want) in [(&lantern, "soul_lantern"), (&pork, "porkchop")] {
        let Some(MetaValue::Stack(st)) = paired_meta(&ev, s.id, 8) else {
            panic!(
                "vanilla: item entity {} must pair DATA_ITEM(8) = {want}:\n{}",
                s.id,
                fmt_events(&ev)
            );
        };
        assert_eq!(st.name(), want, "fixture precondition: the item stack");
        assert_eq!(st.count, 1, "fixture precondition: count 1");
    }
    // Positive: the food is taken + discarded, NOT equipped.
    let ev = await_event(b, &a, m0, 40, "the piglin taking the porkchop", |ev| {
        takes_of(ev, pork.id)
            .iter()
            .any(|(_, _, collector, amount)| *collector == p.id && *amount == 1)
            && removed_at(ev, pork.id).is_some()
    })
    .await;
    let tk = takes_of(&ev, pork.id);
    assert_eq!(
        tk.iter().filter(|(_, item, _, _)| *item == pork.id).count(),
        1,
        "vanilla: exactly one TakeItemEntity for the porkchop:\n{}",
        fmt_events(&ev)
    );
    assert!(
        !super::edge_spawn_support::equipment(&ev, p.id)
            .iter()
            .any(|(slot, _)| *slot == 1),
        "vanilla: food is EATEN (eat → ATE_RECENTLY), never equipped \
         (PiglinAi.pickUpItem :273-279)"
    );
    // Negative: the repellent item stays untouched through the same window
    // (+10t more) — and the piglin keeps its offhand empty throughout.
    steps(b, 10).await;
    let ev = a.events_since(m0);
    assert!(
        takes_of(&ev, lantern.id).is_empty(),
        "vanilla: #minecraft:piglin_repellents is NEVER picked up \
         (PiglinAi.wantsToPickup :400-401):\n{}",
        fmt_events(&ev)
    );
    assert!(
        removed_at(&ev, lantern.id).is_none(),
        "vanilla: the soul lantern item entity survives (nothing takes it)"
    );
}

// ---------------------------------------------------------------------------
// P8 — wire pairing: immune 16 / baby 17 / health 16, accessor space ends
// at 19
// ---------------------------------------------------------------------------

/// VANILLA: the ClassTreeIdRegistry chain (support header): Entity 0-7,
/// LivingEntity 8-14, Mob 15 → `AbstractPiglin.DATA_IMMUNE_TO_ZOMBIFICATION`
/// **16** (`AbstractPiglin.java:27,60-63`; NBT `IsImmuneToZombification`
/// `:68/:76`), `Piglin.DATA_BABY_ID` **17** (`Piglin.java:66,138-143`; NBT
/// `IsBaby` `:95/:103`), charging **18** / dancing **19** TRANSIENT (no NBT
/// pairing — never set on a fresh summon). Pairing syncs only NON-default
/// values: health 16.0 ≠ the 20.0 class default (`Piglin.java:71,155` +
/// `LivingEntity.java:292`), immune/baby true ≠ false defaults.
/// PATH: op 60 blocks east (pairing rows unperturbed); NBT-summon
/// `{PersistenceRequired:1b,IsBaby:1b,IsImmuneToZombification:1b}`.
/// EXPECT: the synced index SET == {9, 16, 17} EXACTLY; wire 9 = 16.0;
/// wire 16 = true; wire 17 = true; NO index ≥ 20 ever (18/19 stay at their
/// false defaults — nothing syncs them).
/// WHY: {9,16,17}-exactness pins BOTH the piglin extension (16/17 exist and
/// carry the NBT flags) and the negative (18/19 never spuriously sync);
/// 16.0 is the piglin-specific health surface (20.0 would pass a laxer
/// check — the blaze/breeze-slice pattern).
/// DETECTS: a missing/extra synched accessor, wrong NBT→wire pairing, a
/// health surface off the piglin row, an out-of-chain index.
/// LIMITS: the baby piglin's behavior rows (avoid/ride-baby-hoglin) are
/// hoglin-family scope (wave 2); 18/19 are exercised only by their
/// never-sync negative here (the crossbow/dance paths are wave-2/excluded).
async fn piglin_wire_pairing_immune16_baby17_health16(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_FAR).await;
    // The mark PRECEDES the summon: the pairing EntityData rows land in the
    // same tracking flush as the AddEntity (the breeze-B1 pattern).
    let m0 = a.mark();
    let s = summon(
        b,
        &a,
        "piglin",
        PIGLIN_CELL,
        "{PersistenceRequired:1b,IsBaby:1b,IsImmuneToZombification:1b}",
    )
    .await;
    let ev = await_event(b, &a, m0, 5, "piglin pairing EntityData", |ev| {
        ev.iter()
            .any(|e| matches!(&e.pkt, Cb::EntityData { id, .. } if *id == s.id))
    })
    .await;
    assert_eq!(
        meta_float(&a, s.id, IDX_HEALTH),
        Some(PIGLIN_MAX_HEALTH),
        "vanilla: fresh piglin health = MAX_HEALTH 16.0 (Piglin.java:71,155 + \
         LivingEntity.java:292)"
    );
    assert_eq!(
        meta_bool(&a, s.id, IDX_IMMUNE_ZOMBIFICATION),
        Some(true),
        "vanilla: IsImmuneToZombification:1b → wire 16 (AbstractPiglin.java:76)"
    );
    assert_eq!(
        meta_bool(&a, s.id, IDX_BABY),
        Some(true),
        "vanilla: IsBaby:1b → wire 17 (Piglin.java:103)"
    );
    let mut idx: Vec<u8> = synced_indices(&ev, s.id);
    idx.sort_unstable();
    idx.dedup();
    assert!(
        idx.iter().all(|i| *i <= IDX_DANCING),
        "vanilla: the piglin accessor space ends at 19 — got an out-of-chain \
         index: {idx:?}"
    );
    assert_eq!(
        idx,
        vec![IDX_HEALTH, IDX_IMMUNE_ZOMBIFICATION, IDX_BABY],
        "vanilla: the pairing syncs EXACTLY {{9,16,17}} — 18/19 stay at their \
         false defaults (transient accessors): {idx:?}"
    );
}

// ---------------------------------------------------------------------------
// P9 — brute wire pairing: health 50, accessor space ends at 16
// ---------------------------------------------------------------------------

/// VANILLA: `PiglinBrute` defines NOTHING beyond the AbstractPiglin 16
/// (no `defineSynchedData` — whole-file grep; `PiglinBrute.java:34,45-46`
/// MAX_HEALTH 50.0). The fresh-summon pairing therefore syncs ONLY wire 9
/// (50.0 ≠ the 20.0 default); indices 17+ (the piglin-only baby/charging/
/// dancing accessors) must NEVER appear on a brute.
/// PATH: op 60 blocks east; NBT-summon `minecraft:piglin_brute
/// {PersistenceRequired:1b}`.
/// EXPECT: wire 9 = 50.0; the synced index SET == {9} EXACTLY; NO index
/// ≥ 17 ever.
/// WHY: {9}-exactness is the brute-chain-ends-at-16 negative (a stray 17+
/// would mean a wrong accessor assignment); 50.0 is the brute-specific
/// health surface.
/// DETECTS: a brute with the piglin accessor space bleeding over, a wrong
/// MAX_HEALTH, a spurious sync.
/// LIMITS: the brute's combat/golden-axe surfaces are wave-2/excluded here
/// (its anger path shares `PiglinAi.maybeRetaliate` — P5 covers the shared
/// code on the piglin side).
async fn piglin_brute_wire_pairing_health50_ends_at_16(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_FAR).await;
    // The mark PRECEDES the summon (the same-flush pairing rows — P8).
    let m0 = a.mark();
    let s = summon(
        b,
        &a,
        "piglin_brute",
        PIGLIN_CELL,
        "{PersistenceRequired:1b}",
    )
    .await;
    let ev = await_event(b, &a, m0, 5, "brute pairing EntityData", |ev| {
        ev.iter()
            .any(|e| matches!(&e.pkt, Cb::EntityData { id, .. } if *id == s.id))
    })
    .await;
    assert_eq!(
        meta_float(&a, s.id, IDX_HEALTH),
        Some(BRUTE_MAX_HEALTH),
        "vanilla: fresh brute health = MAX_HEALTH 50.0 (PiglinBrute.java:34,45-46 + \
         LivingEntity.java:292)"
    );
    let mut idx: Vec<u8> = synced_indices(&ev, s.id);
    idx.sort_unstable();
    idx.dedup();
    assert!(
        idx.iter().all(|i| *i < IDX_BABY),
        "vanilla: the brute accessor space ends at AbstractPiglin 16 — \
         indices 17+ are piglin-only: {idx:?}"
    );
    assert_eq!(
        idx,
        vec![IDX_HEALTH],
        "vanilla: the fresh-brute pairing syncs ONLY wire 9 (50.0 ≠ 20.0; \
         every other accessor is at its default): {idx:?}"
    );
}

// ---------------------------------------------------------------------------
// P10 — piglin XP: player kill → Fibonacci {3,1,1} (mergeable tail), death +
// hurt sounds, /kill no-orb negative
// ---------------------------------------------------------------------------

/// VANILLA: `LivingEntity.dropExperience :1663-1667` (gate:
/// `lastHurtByPlayerMemoryTime > 0` + `shouldDropExperience` + MOB_DROPS) →
/// `ExperienceOrb.award` → `awardWithDirection :206-218` →
/// `getExperienceValue :357-359` FIBONACCI LADDER: 5 → 3 (≥3) + 1 + 1 →
/// `tryMergeToExisting :222-235` MAY merge the two value-1 orbs (1/40 coin
/// flip per pair) → AddEntity count ∈ {2, 3}, value multiset {3,1,1} or
/// {3,1}, sum 5. Death sound: the LETHAL branch of `hurtServer
/// :1331-1343` (method at `:1254`) → `makeSound(getDeathSound) :1334`
/// (server-side); `playHurtSound :1341` is the NON-lethal else branch, so
/// NO server-side hurt sound fires (the client `handleDamageEvent
/// :2184-2190` hurt sound is an oracle gap); adult pitch (0.8, 1.2)
/// (`getVoicePitch :2457-2459`). `/kill` applies `genericKill` WITHOUT a killer entity →
/// `lastHurtByPlayerMemoryTime == 0` → the gate fails → ZERO orbs (the
/// blaze-slice negative pattern).
/// PATH: op 5 blocks east (≤16 sound range); NBT-summon piglin;
/// `/damage ... 100 minecraft:generic by <op>` (attribution arms the gate);
/// then a second NBT-summon at a DISTINCT cell with a unique CustomName +
/// `/kill @e[name=KillNeg,limit=1]` (a type selector would re-select the
/// FIRST — still-DYING, removal-pending — piglin instead).
/// EXPECT: the death anchor (first orb, `LivingEntity.die :1602-1611`) ≤10t
/// with `entity.piglin.death` near the cell (pitch band) and NO server-side
/// `entity.piglin.hurt` (a LETHAL /damage takes the isDeadOrDying branch —
/// makeSound(getDeathSound) :1334; playHurtSound :1341 is the non-lethal
/// else branch; the client-side handleDamageEvent hurt sound is an oracle
/// gap); RemoveEntity ≤30t (the dead-mob cleanup lingers in
/// Pose.DYING — the breeze-slice window); orbs ∈ {2, 3} with sorted values
/// [1,1,3] or [1,3], sum 5; the /kill piglin (unique CustomName cell,
/// `name=KillNeg` selector): RemoveEntity ≤30t + ZERO new orb AddEntity —
/// `LivingEntity.kill :320-322` routes /kill through
/// hurtServer(genericKill, MAX_VALUE) → the SAME lethal branch → die →
/// DYING-pose linger (the `Entity.kill :434-437` immediate remove is the
/// non-living override only).
/// WHY: the split VALUES are deterministic (no RNG in the ladder) — only
/// the merge is a bounded coin flip, so the {2,3}/multiset invariant is the
/// RNG-safe exactness; the /kill row proves the gate keys on the PLAYER
/// attribution, not on dying per se.
/// DETECTS: a wrong xpReward, a plain ≥7/≥3 split (would give [3,1,1]→ok
/// but 20→[7,7,3,3]≠[17,3] — P11 catches that), orbs on /kill, missing
/// death/hurt sounds.
/// LIMITS: orb positions/directions are RNG (never asserted); which of the
/// two merge branches fires is a 1/40 coin flip (the multiset covers both);
/// orb collection by the op is out of scope.
async fn piglin_player_kill_xp_5_split_death_hurt_kill_negative(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_KILL_P).await;
    let p = summon(b, &a, "piglin", PIGLIN_KILL, "{PersistenceRequired:1b}").await;
    let m0 = a.mark();
    cmd(
        b,
        &a,
        &damage_by(OP, "piglin", 100.0),
        "commands.damage.success",
    )
    .await;
    // Death anchor = the first orb (orbs spawn ON the die tick —
    // `LivingEntity.die :1602-1611` drops the loot/orbs synchronously);
    // the RemoveEntity of a dead mob lingers in Pose.DYING until the
    // server cleanup (the breeze-slice 30-tick pattern), so it gets its
    // own wider await.
    let ev = await_event(b, &a, m0, 10, "the piglin dies", |ev| !orbs(ev).is_empty()).await;
    let hurt = entity_sounds(&ev, "entity.piglin.hurt", PIGLIN_KILL);
    let death = entity_sounds(&ev, "entity.piglin.death", PIGLIN_KILL);
    assert!(
        !death.is_empty() && hurt.is_empty(),
        "vanilla: a LETHAL /damage takes the isDeadOrDying branch — \
         makeSound(getDeathSound) (:1334, server-side) plays PIGLIN_DEATH, \
         and playHurtSound (:1341) is the NON-lethal else branch, so NO \
         server-side PIGLIN_HURT fires (the client-side handleDamageEvent \
         hurt sound is an oracle gap — ClientboundDamageEventPacket.handle \
         :56). death={} hurt={}",
        death.len(),
        hurt.len()
    );
    for (_, vol, pitch) in death.iter() {
        assert!(
            *pitch > 0.8 && *pitch < 1.2 && *vol == 1.0,
            "vanilla: adult pitch band (0.8, 1.2), volume 1.0 (LivingEntity.java:2457-2459)"
        );
    }
    let _rem = await_event(b, &a, m0, 30, "the dead piglin is removed", |ev| {
        removed_at(ev, p.id).is_some()
    })
    .await;
    steps(b, 3).await;
    let ev = a.events_since(m0);
    let orb_rows = orbs(&ev);
    assert!(
        (2..=3).contains(&orb_rows.len()),
        "vanilla: 5 XP → the {{3,1,1}} split, the two 1s MAY merge (1/40) → \
         2 or 3 orbs: {orb_rows:?}"
    );
    let mut vals: Vec<i32> = orb_rows.iter().map(|(_, _, v)| *v).collect();
    vals.sort_unstable();
    assert!(
        vals == vec![1, 1, 3] || vals == vec![1, 3],
        "vanilla: the value multiset is the Fibonacci split of 5 \
         (ExperienceOrb.java:357-359): {vals:?}"
    );
    assert_eq!(
        vals.iter().sum::<i32>(),
        PIGLIN_XP,
        "vanilla: the orb values sum to the xpReward 5"
    );
    // The /kill negative: no killer entity → the dropExperience gate fails.
    // p2 carries a UNIQUE CustomName so /kill targets it exactly —
    // `@e[type=piglin,limit=1]` would re-select the FIRST (still-DYING,
    // removal-pending ≤30t) kill piglin instead.
    let p2 = summon(
        b,
        &a,
        "piglin",
        PIGLIN_KILL2,
        "{PersistenceRequired:1b,CustomName:\"KillNeg\",CustomNameVisible:0b}",
    )
    .await;
    let m1 = a.mark();
    cmd(
        b,
        &a,
        "kill @e[name=KillNeg,limit=1]",
        "commands.kill.success.single",
    )
    .await;
    // /kill on a MOB routes through LivingEntity.kill :320-322 —
    // hurtServer(genericKill, MAX_VALUE) → the lethal isDeadOrDying
    // branch → die → the SAME DYING-pose linger as any death (the
    // breeze 30t window); Entity.kill :434-437's immediate remove is the
    // NON-living override only.
    await_event(b, &a, m1, 30, "the /kill'd piglin is removed", |ev| {
        removed_at(ev, p2.id).is_some()
    })
    .await;
    steps(b, 3).await;
    let ev = a.events_since(m1);
    assert!(
        removed_at(&ev, p2.id).is_some(),
        "vanilla: /kill removes the piglin (KillCommand.java)"
    );
    assert!(
        orbs(&ev).is_empty(),
        "vanilla: /kill has NO killer entity → lastHurtByPlayerMemoryTime \
         stays 0 → the dropExperience gate (:1663-1667) drops ZERO orbs:\n{}",
        fmt_events(&ev)
    );
}

// ---------------------------------------------------------------------------
// P11 — brute XP: player kill → EXACTLY two orbs {17, 3} + death sounds
// ---------------------------------------------------------------------------

/// VANILLA: `PiglinBrute` constructor `xpReward = 20` (`PiglinBrute.java:42`)
/// → the Fibonacci ladder: 20 → 17 (≥17) + 3 (≥3) — DISTINCT values, so
/// `tryMergeToExisting` (which requires EQUAL values) can NEVER merge them →
/// EXACTLY two orbs, values {17, 3}, sum 20 (the deterministic complement
/// of P10's mergeable tail — together they pin the full ladder for both
/// reward rows). Death sound: `PiglinBrute.getDeathSound`
/// (`PiglinBrute.java:126-128` — `entity.piglin_brute.death`), adult
/// pitch band. A LETHAL /damage takes the `isDeadOrDying` branch
/// (`LivingEntity.hurtServer :1331-1343`; method at `:1254`) →
/// `makeSound(getDeathSound)`
/// (:1334, server-side); `playHurtSound` (:1341) is the NON-lethal else
/// branch, so NO server-side `entity.piglin_brute.hurt` fires (the
/// client-side handleDamageEvent hurt sound is an oracle gap).
/// PATH: op 5 blocks east of the brute cell; NBT-summon
/// `minecraft:piglin_brute`; `/damage ... 100 minecraft:generic by <op>`.
/// EXPECT: the death anchor (first orb, `LivingEntity.die :1602-1611`)
/// ≤10t with `entity.piglin_brute.death` near the cell and NO server-side
/// the cell; RemoveEntity ≤30t (the dead-mob cleanup lingers in Pose.DYING
/// — the breeze-slice window); EXACTLY two orb AddEntitys, values {17, 3},
/// sum 20.
/// WHY: 20 is the one reward whose split has no repeated value → the orb
/// COUNT is deterministic (2) — the strictest XP row in the slice; it also
/// discriminates the real ladder from a plain ≥7/≥3 split (which would
/// yield [7,7,3,3] = four orbs).
/// DETECTS: a wrong brute xpReward, the plain-split regression, a merge of
/// distinct values, missing brute death/hurt sounds.
/// LIMITS: orb positions/directions are RNG (never asserted); the brute's
/// combat/anger surfaces are wave-2/excluded (the shared `maybeRetaliate`
/// code is P5's subject).
async fn piglin_brute_player_kill_xp_17_3_death_sound(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_KILL_B).await;
    let p = summon(
        b,
        &a,
        "piglin_brute",
        BRUTE_KILL,
        "{PersistenceRequired:1b}",
    )
    .await;
    let m0 = a.mark();
    cmd(
        b,
        &a,
        &damage_by(OP, "piglin_brute", 100.0),
        "commands.damage.success",
    )
    .await;
    // Same death-anchor pattern as P10: the first orb lands on the die
    // tick (`LivingEntity.die :1602-1611`); the dead-mob RemoveEntity
    // lingers until the server cleanup (breeze-slice 30-tick pattern).
    let ev = await_event(b, &a, m0, 10, "the brute dies", |ev| !orbs(ev).is_empty()).await;
    let hurt = entity_sounds(&ev, "entity.piglin_brute.hurt", BRUTE_KILL);
    let death = entity_sounds(&ev, "entity.piglin_brute.death", BRUTE_KILL);
    assert!(
        !death.is_empty() && hurt.is_empty(),
        "vanilla: a LETHAL /damage takes the isDeadOrDying branch — \
         makeSound(getDeathSound) (:1334, server-side) plays \
         PIGLIN_BRUTE_DEATH (PiglinBrute.java:126-128), and \
         playHurtSound (:1341) is the NON-lethal else branch, so NO \
         server-side PIGLIN_BRUTE_HURT fires (client-side handleDamageEvent \
         is an oracle gap). hurt={} death={}",
        hurt.len(),
        death.len()
    );
    let _rem = await_event(b, &a, m0, 30, "the dead brute is removed", |ev| {
        removed_at(ev, p.id).is_some()
    })
    .await;
    let ev = a.events_since(m0);
    let orb_rows = orbs(&ev);
    let mut vals: Vec<i32> = orb_rows.iter().map(|(_, _, v)| *v).collect();
    vals.sort_unstable();
    assert_eq!(
        vals,
        vec![3, 17],
        "vanilla: 20 XP → 17+3 EXACTLY (the Fibonacci ladder; distinct \
         values never merge — ExperienceOrb.java:357-359, :222-235)"
    );
    assert_eq!(
        vals.iter().sum::<i32>(),
        BRUTE_XP,
        "vanilla: the orb values sum to the xpReward 20"
    );
}
