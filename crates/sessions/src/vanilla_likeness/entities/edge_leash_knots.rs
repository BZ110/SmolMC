//! Fence knot creation, transfer, shearing, destruction, and fence-survival checks.
//!
//! VANILLA (`unz/`):
//! - `world/item/LeadItem.java:27-79`
//! - `world/entity/decoration/LeashFenceKnotEntity.java:40-192`
//! - `world/entity/decoration/BlockAttachedEntity.java:42-111`
//! - `data/minecraft/tags/block/fences.json` / `BlockTags.FENCES`
//!
//! DEDUP BOUNDARY:
//! - Basic player-pig attach & release (`edge_sync_events::lead_attach_and_release_send_entity_link`)
//!   and saved `{leash:[I;...]}` knot restore + late-joiner pairing + knot `/kill`
//!   (`world/edge_waudit_trk_link`) already exist elsewhere and are not repeated.

use super::edge_leash_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// VANILLA:
/// - `LeadItem.useOn` (`LeadItem.java:27-41`): checks `state.is(BlockTags.FENCES)`.
///   Non-fences (`stone`, `cobblestone_wall`, `oak_fence_gate`) return `PASS`
///   without touching the player's leashed pig.
/// - `LeadItem.bindPlayerMobs` (`LeadItem.java:43-78`): `leashableInArea` searches
///   32x32x32 around fence center `(bx+0.5, by+0.5, bz+0.5)`; for a pig whose
///   center distance to the knot exceeds `LEASH_TOO_FAR_DIST` (12.0,
///   `Leashable.java:34,58,198`), `canHaveALeashAttachedTo` returns `false`,
///   `existingKnot` was empty so `activeKnot.discard()` cleans up, and `PASS`
///   is returned — no knot stays tracked and no `SetEntityLink` arrives.
/// - `ServerGamePacketListenerImpl.handleUseItemOn` (`ServerGamePacketListenerImpl.java:1568`)
///   requires `player.isWithinBlockInteractionRange(pos, 1.0)` (`4.5 + 1.0 = 5.5`).
/// - Inside 12.0 blocks on `oak_fence`: spawns `AddEntity(leash_knot)` at
///   `[bx as f64, by as f64, bz as f64]` (`data=0`, `LeashFenceKnotEntity.java:180-182`),
///   emits `SetEntityLink(pig, knot)`, and plays `SoundEvents.LEAD_TIED`
///   (`NEUTRAL=6`, volume `1.0`, pitch `1.0`, `LeashFenceKnotEntity.java:175-177`).
/// EXPECT: non-fences and `[17, 64, 3]` (dist `15.0 > 12.0` from pig, `4.0 <= 5.5` from
///   player) produce no `SetEntityLink`, no `leash_knot` left tracked, and no `LEAD_TIED`;
///   `[6, 64, 3]` spawns one `leash_knot` at `[6.0, 64.0, 3.0]` (`data = 0`), links
///   `pig -> knot`, plays `item.lead.tied`, and preserves the remaining 1 lead in slot 0.
/// DETECTS: allowing walls/gates/solid blocks to hold fence knots, leaking a
///   discarded knot on >12.0 distance rejection, skipping `LeadItem.useOn`, or
///   wrong knot AddEntity coords/data.
async fn sc_leash_knot_fence_attach_reject_and_too_far(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 3.5]).await;
    b.set_block([5, 64, 3], "stone", &[]).await;
    b.set_block([5, 64, 4], "cobblestone_wall", &[]).await;
    b.set_block([5, 64, 5], "oak_fence_gate", &[]).await;
    b.set_block([17, 64, 3], "oak_fence", &[]).await;
    b.set_block([6, 64, 3], "oak_fence", &[]).await;
    steps(b, 2).await;

    let (_, pig, _, _) = summon_wait_trim(b, &a, "pig", [2.5, 64.0, 3.5], "{NoAI:1b}").await;
    // Give 2 leads so 1 lead remains in hand during `use_item_on` after leashing pig.
    inventory(b, &a, OP, &[(0, "lead", 2)]).await;

    // Attach pig to player first (consumes 1 lead, leaving 1 in hotbar slot 0).
    let m0 = a.mark();
    poke(b, &a, pig).await;
    await_link_for(b, &a, m0, pig, a.entity(), 10, "pig leashed to player").await;

    // Non-fence blocks must reject LeadItem.useOn (pig remains leashed to player, 0 knots spawned).
    let knot_ty = vanilla::entity_type("leash_knot");
    for (idx, pos) in [[5, 64, 3], [5, 64, 4], [5, 64, 5]].into_iter().enumerate() {
        let m = a.mark();
        a.send(out::use_item_on(
            0,
            pos,
            1,
            [0.5, 1.0, 0.5],
            false,
            idx as i32 + 1,
        ));
        assert_no_link_for(b, &a, m, pig, 3, "non-fence LeadItem.useOn").await;
        let ev = a.events_since(m);
        assert!(
            added(&ev, knot_ty).is_empty(),
            "non-fence {pos:?} must not spawn leash_knot:\n{}",
            fmt_events(&ev)
        );
    }

    // Move player to x=13.0 so far fence [17, 64, 3] (center 17.5) is 4.5 blocks away
    // (<= 5.5 block interaction range) and pig is at x=2.5 (10.5 <= 12.0 from player),
    // while fence center [17.5] is 15.0 > 12.0 from pig -> bindPlayerMobs discards temp knot.
    cmd(
        b,
        &a,
        "tp @s 13.0 64.0 3.5",
        "commands.teleport.success.location.single",
    )
    .await;
    let m_far = a.mark();
    a.send(out::use_item_on(
        0,
        [17, 64, 3],
        1,
        [0.5, 1.0, 0.5],
        false,
        10,
    ));
    assert_no_link_for(b, &a, m_far, pig, 3, "too-far fence knot (>12.0)").await;
    let ev_far = a.events_since(m_far);
    let temp_knots = added(&ev_far, knot_ty);
    assert!(
        links_for(&ev_far, pig).is_empty()
            && !temp_knots.is_empty()
            && temp_knots
                .iter()
                .all(|(_, id, _, _)| removed_at(&ev_far, *id).is_some()
                    && !a.st().entities.contains_key(id))
            && sounds_named(&ev_far, "item.lead.tied").is_empty(),
        ">12.0 fence click must immediately discard temp knot(s) and emit no link/sound:\n{}",
        fmt_events(&ev_far)
    );

    // Return player & pig near [6, 64, 3] and invoke LeadItem.useOn with lead in hand: attaches.
    cmd(
        b,
        &a,
        "tp @s 3.5 64.0 3.5",
        "commands.teleport.success.location.single",
    )
    .await;
    cmd(
        b,
        &a,
        "tp @e[type=minecraft:pig,limit=1] 2.5 64.0 3.5",
        "commands.teleport.success.location.single",
    )
    .await;
    steps(b, 1).await;
    let m_ok = a.mark();
    a.send(out::use_item_on(
        0,
        [6, 64, 3],
        1,
        [0.5, 1.0, 0.5],
        false,
        11,
    ));
    let ev_ok = await_event(b, &a, m_ok, 10, "leash_knot spawned + pig linked", |ev| {
        !added(ev, knot_ty).is_empty()
            && links(ev).iter().any(|(s, d)| *s == pig && *d != a.entity())
    })
    .await;
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(
        slot(&a, 36).count,
        1,
        "LeadItem.bindPlayerMobs must not consume extra lead from hand"
    );
    let knots = added(&ev_ok, knot_ty);
    assert_eq!(knots.len(), 1, "expected exactly one leash_knot");
    let (_, knot_id, knot_pos, _) = knots[0];
    assert_eq!(
        knot_pos,
        [6.0, 64.0, 3.0],
        "ClientboundAddEntityPacket(knot, 0, blockPos) uses integer block coordinates"
    );
    let data = ev_ok.iter().find_map(|e| match e.pkt {
        Cb::AddEntity { id, data, .. } if id == knot_id => Some(data),
        _ => None,
    });
    assert_eq!(data, Some(0), "leash_knot AddEntity data must be 0");
    assert!(
        links_for(&ev_ok, pig).contains(&knot_id),
        "pig must link to knot {knot_id}:\n{}",
        fmt_events(&ev_ok)
    );
    assert_sound(
        &ev_ok,
        "item.lead.tied",
        SRC_NEUTRAL,
        1.0,
        1.0,
        "knot placement",
    );
    a.assert_healthy();
}

/// VANILLA (`LeashFenceKnotEntity.java:74-135`):
/// - Attaching a second player-leashed mob via `interact` on an existing knot
///   reuses that `LeashFenceKnotEntity` (no duplicate `leash_knot`), sets
///   `SetEntityLink(pig2, knot)`, and plays `SoundEvents.LEAD_TIED` (NEUTRAL 1.0/1.0).
/// - Empty-hand non-sneaking `interact` on the knot transfers ALL attached mobs
///   to `player` (`SetEntityLink(pig1, me)` & `SetEntityLink(pig2, me)`) without
///   dropping leads, plays `LEAD_TIED`, and calls `notifyLeasheeRemoved` ->
///   `this.discard()` (`RemoveEntities` contains `knot`).
/// EXPECT: attaching `pig2` to an existing knot spawns 0 additional knots and emits
///   `SetEntityLink(pig2, knot)` + `LEAD_TIED`; empty-hand retrieval links both pigs
///   back to `me`, drops 0 leads, and discards `knot`.
/// DETECTS: spawning duplicate knots, leaving half the mobs on the knot on retrieve,
///   failing to discard an empty knot, or erroneously dropping lead items on transfer.
async fn sc_leash_knot_interact_reattach_and_retrieve(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 3.5]).await;
    b.set_block([5, 64, 3], "oak_fence", &[]).await;
    steps(b, 2).await;

    let (_, pig1, _, _) = summon_wait_trim(b, &a, "pig", [2.5, 64.0, 2.5], "{NoAI:1b}").await;
    // Place pig2 slightly further (d^2 = 5.0 vs 2.0 from a) so `sort=furthest` never ties.
    let (_, pig2, _, _) = summon_wait_trim(b, &a, "pig", [2.5, 64.0, 5.5], "{NoAI:1b}").await;
    inventory(b, &a, OP, &[(0, "lead", 2)]).await;

    // Leash pig1 to player -> attach to fence knot at [5, 64, 3].
    let m1 = a.mark();
    poke(b, &a, pig1).await;
    await_link_for(b, &a, m1, pig1, a.entity(), 10, "pig1 to player").await;

    let knot_ty = vanilla::entity_type("leash_knot");
    let mk = a.mark();
    a.send(out::use_item_on(
        0,
        [5, 64, 3],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    let ev_k = await_event(b, &a, mk, 10, "knot created", |ev| {
        !added(ev, knot_ty).is_empty()
    })
    .await;
    let knot = added(&ev_k, knot_ty)[0].1;

    // Leash pig2 to player, then interact directly with existing knot.
    let m2 = a.mark();
    poke(b, &a, pig2).await;
    await_link_for(b, &a, m2, pig2, a.entity(), 10, "pig2 to player").await;

    let m_attach2 = a.mark();
    poke(b, &a, knot).await;
    let ev_a2 = await_link_for(
        b,
        &a,
        m_attach2,
        pig2,
        knot,
        10,
        "pig2 tied to existing knot",
    )
    .await;
    assert!(
        added(&ev_a2, knot_ty).is_empty(),
        "reattaching to existing knot must not spawn a second knot"
    );
    assert_sound(
        &ev_a2,
        "item.lead.tied",
        SRC_NEUTRAL,
        1.0,
        1.0,
        "knot reattach",
    );

    // Empty hand, not sneaking -> retrieve BOTH pigs to player & discard knot.
    clear(b, &a, OP).await;
    let m_ret = a.mark();
    poke(b, &a, knot).await;
    let ev_ret = await_event(
        b,
        &a,
        m_ret,
        10,
        "knot transfer to player + knot removed",
        |ev| {
            links_for(ev, pig1).contains(&a.entity())
                && links_for(ev, pig2).contains(&a.entity())
                && removed_at(ev, knot).is_some()
        },
    )
    .await;
    assert_eq!(
        item_drops(&ev_ret),
        0,
        "retrieving leashees from knot to player must not drop lead items:\n{}",
        fmt_events(&ev_ret)
    );
    assert_sound(
        &ev_ret,
        "item.lead.tied",
        SRC_NEUTRAL,
        1.0,
        1.0,
        "knot retrieve",
    );
    a.assert_healthy();
}

/// VANILLA:
/// - Shearing a knot (`LeashFenceKnotEntity.java:78-87` -> `Entity.java:2507-2509`):
///   drops one `lead` per attached mob (`item_drops == 2`), emits `SetEntityLink(*, 0)`,
///   plays `SoundEvents.SHEARS_SNIP` (`PLAYERS=7`, `1.0`, `1.0`), wears shears by 1,
///   and discards the knot once its last leashee is removed (`LeashFenceKnotEntity.java:130-134`).
/// - Attacking a knot (`BlockAttachedEntity.hurtServer:97-110` -> `dropItem` at
///   `LeashFenceKnotEntity.java:63-64`): kills knot & emits `item.lead.untied`
///   (`NEUTRAL=6`, `1.0/1.0`); next tick `Leashable.tickLeash:161-166` unleashes via
///   `ENTITY_DROPS` (`true` -> 1 lead drop, `false` -> 0 drops + `SetEntityLink(*, 0)`).
/// - Breaking the supporting fence block (`BlockAttachedEntity.tick:48-55` ->
///   `LeashFenceKnotEntity.survives:139`): after `ticksSinceLastCheck` reaches 100
///   (tick `101` of missing fence), knot discards with `item.lead.untied` and unleashes.
/// EXPECT: shearing wears shears by 1, drops 2 leads, and discards `knot1`; attacking
///   with `entity_drops=false` drops 0 items and unlinks `pig1`; after breaking
///   `fence2`, `knot3` stays alive across 90 ticks before discarding by tick ~101.
/// DETECTS: ignoring shears on knots, missing `entity_drops` suppression on knot break,
///   or wrong `100`-tick fence survival check interval.
async fn sc_leash_knot_shears_attack_and_fence_break(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 3.5]).await;
    let fence1 = [5, 64, 3];
    let fence2 = [9, 64, 3];
    b.set_block(fence1, "oak_fence", &[]).await;
    b.set_block(fence2, "oak_fence", &[]).await;
    steps(b, 2).await;

    let (_, pig1, _, _) = summon_wait_trim(b, &a, "pig", [2.5, 64.0, 2.5], "{NoAI:1b}").await;
    // Place pig2 slightly further (d^2 = 5.0 vs 2.0 from a) so `sort=furthest` never ties.
    let (_, pig2, _, _) = summon_wait_trim(b, &a, "pig", [2.5, 64.0, 5.5], "{NoAI:1b}").await;
    let knot_ty = vanilla::entity_type("leash_knot");

    // Helper: tie listed pigs to a fence via player leads.
    inventory(b, &a, OP, &[(0, "lead", 2)]).await;
    let m = a.mark();
    poke(b, &a, pig1).await;
    poke(b, &a, pig2).await;
    await_event(b, &a, m, 10, "both pigs leashed to player", |ev| {
        links_for(ev, pig1).contains(&a.entity()) && links_for(ev, pig2).contains(&a.entity())
    })
    .await;

    let mk = a.mark();
    a.send(out::use_item_on(0, fence1, 1, [0.5, 1.0, 0.5], false, 1));
    let ev_k1 = await_event(b, &a, mk, 10, "knot1 created", |ev| {
        !added(ev, knot_ty).is_empty()
    })
    .await;
    let knot1 = added(&ev_k1, knot_ty)[0].1;

    // 1) Shearing knot1 removes both leashes, wears shears 1, plays SHEARS_SNIP, discards knot1.
    inventory(b, &a, OP, &[(0, "shears", 1)]).await;
    let m_shear = a.mark();
    poke(b, &a, knot1).await;
    let ev_sh = await_event(b, &a, m_shear, 10, "knot1 sheared", |ev| {
        links_for(ev, pig1).contains(&0)
            && links_for(ev, pig2).contains(&0)
            && removed_at(ev, knot1).is_some()
    })
    .await;
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(
        slot(&a, 36).damage().unwrap_or(0),
        1,
        "shears must take 1 damage"
    );
    assert_eq!(
        item_drops(&ev_sh),
        2,
        "shearing knot drops 1 lead per attached pig"
    );
    assert_sound(
        &ev_sh,
        "item.shears.snip",
        SRC_PLAYERS,
        1.0,
        1.0,
        "shearing knot",
    );

    // 2) Attacking knot with entity_drops=false emits item.lead.untied and drops 0 items.
    cmd(
        b,
        &a,
        "gamerule minecraft:entity_drops false",
        "commands.gamerule.set",
    )
    .await;
    clear(b, &a, OP).await;
    inventory(b, &a, OP, &[(0, "lead", 1)]).await;
    let m_l = a.mark();
    poke(b, &a, pig1).await;
    await_link_for(b, &a, m_l, pig1, a.entity(), 10, "pig1 re-leashed").await;
    let mk2 = a.mark();
    a.send(out::use_item_on(0, fence1, 1, [0.5, 1.0, 0.5], false, 2));
    let ev_k2 = await_event(b, &a, mk2, 10, "knot2 created", |ev| {
        !added(ev, knot_ty).is_empty()
    })
    .await;
    let knot2 = added(&ev_k2, knot_ty)[0].1;

    let m_atk = a.mark();
    a.send(out::attack(knot2));
    let ev_atk = await_event(b, &a, m_atk, 10, "knot2 killed + pig1 unlinked", |ev| {
        removed_at(ev, knot2).is_some() && links_for(ev, pig1).contains(&0)
    })
    .await;
    assert_sound(
        &ev_atk,
        "item.lead.untied",
        SRC_NEUTRAL,
        1.0,
        1.0,
        "knot attack",
    );
    assert_eq!(
        item_drops(&ev_atk),
        0,
        "entity_drops=false must suppress lead drop when knot holder is killed:\n{}",
        fmt_events(&ev_atk)
    );
    cmd(
        b,
        &a,
        "gamerule minecraft:entity_drops true",
        "commands.gamerule.set",
    )
    .await;

    // 3) Kill `pig2` so `pig1` is the sole pig, then re-tie `pig1` to `fence2` ([9, 64, 3]),
    // break fence2 -> BlockAttachedEntity survives until ticksSinceLastCheck++ >= 100
    // (must stay alive across 90 ticks, then discard with item.lead.untied + drop by tick 110).
    kill_one(b, &a, "@e[type=minecraft:pig,sort=furthest,limit=1]").await;
    cmd(
        b,
        &a,
        "tp @s 7.5 64.0 3.5",
        "commands.teleport.success.location.single",
    )
    .await;
    steps(b, 2).await;
    let m_p = a.mark();
    cmd(
        b,
        &a,
        "tp @e[type=minecraft:pig,limit=1] 8.5 64.0 3.5",
        "commands.teleport.success.location.single",
    )
    .await;
    inventory(b, &a, OP, &[(0, "lead", 1)]).await;
    poke(b, &a, pig1).await;
    await_link_for(b, &a, m_p, pig1, a.entity(), 10, "pig1 leashed near fence2").await;

    let mk3 = a.mark();
    a.send(out::use_item_on(0, fence2, 1, [0.5, 1.0, 0.5], false, 3));
    let ev_k3 = await_event(b, &a, mk3, 10, "knot3 created on fence2", |ev| {
        !added(ev, knot_ty).is_empty()
    })
    .await;
    let knot3 = added(&ev_k3, knot_ty)[0].1;

    // Remove fence2 and step 90 ticks: knot3 MUST stay alive until `ticksSinceLastCheck >= 100`.
    b.set_block(fence2, "air", &[]).await;
    let m_surv = a.mark();
    steps(b, 90).await;
    assert!(
        removed_at(&a.events_since(m_surv), knot3).is_none(),
        "knot3 must survive past 90 ticks before ticksSinceLastCheck reaches 100"
    );
    let ev_die = await_event(
        b,
        &a,
        m_surv,
        20,
        "knot3 fails survives() check + unleashes pig1",
        |ev| removed_at(ev, knot3).is_some() && links_for(ev, pig1).contains(&0),
    )
    .await;
    assert_sound(
        &ev_die,
        "item.lead.untied",
        SRC_NEUTRAL,
        1.0,
        1.0,
        "fence break knot discard",
    );
    assert!(item_drops(&ev_die) >= 1, "broken fence knot must drop lead");
    a.assert_healthy();
}

dual! {
    leash_knot_attach / leash_knot_attach_stock => sc_leash_knot_fence_attach_reject_and_too_far();
    leash_knot_transfer / leash_knot_transfer_stock => sc_leash_knot_interact_reattach_and_retrieve();
    leash_knot_removal / leash_knot_removal_stock => sc_leash_knot_shears_attack_and_fence_break();
}
