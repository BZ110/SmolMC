//! `ClientboundSetEntityDataPacket`: pairing metadata vs default skipping,
//! base `Entity` accessors and shared flag bits, `/data merge entity`
//! deltas, glowing / invisibility through `/effect` (`edge_sync`).
//! Status: awaiting independent validation.
//!
//! Index map (`network/syncher/SynchedEntityData.defineId` order per class):
//! `Entity` 0 shared flags (BYTE), 1 air (INT), 2 custom name
//! (OPTIONAL_COMPONENT), 3 name visible, 4 silent, 5 no gravity (BOOLEAN),
//! 6 pose (POSE), 7 ticks frozen (INT); `LivingEntity` 8 living flags,
//! 9 health, 10 effect particles, 11 effect ambience, 12 arrows, 13 stingers,
//! 14 sleeping pos; `Mob` 15 mob flags (bit 0 NoAI); `PrimedTnt` 8 fuse,
//! 9 block state; `ArmorStand` 15 client flags.
use super::edge_sync_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Spec};
use crate::vanilla_likeness::vanilla;

const PIG: [f64; 3] = [3.5, 64.0, 0.5];
const PIG_SEL: &str = "@e[type=minecraft:pig,limit=1]";

fn b(v: bool) -> MetaValue {
    MetaValue::Bool(v)
}

/// VANILLA: `network/syncher/SynchedEntityData.java` `getNonDefaultValues`
///   (values whose `initialValue` differs, in id order, null if none);
///   `server/level/ServerEntity.java` constructor snapshots it and
///   `sendPairingData` sends it right after AddEntity only when non-null.
///   `LivingEntity` constructor sets health to max health (default 1.0);
///   `Mob.readAdditionalSaveData` `setNoAi` sets mob flag bit 0;
///   `PrimedTnt.readAdditionalSaveData` `setFuse(getShortOr("fuse", 80))`
///   (default 80); `ArmorStand` `Invisible` → `setInvisible` (flag bit 5).
/// EXPECT pairing metadata: pig {NoAI} → [(9, 10.0), (15, 1)]; tnt {} → no
///   SetEntityData at all; tnt {fuse:40s} → [(8, 40)]; armor_stand
///   {Invisible, NoGravity} → [(0, 0x20), (5, true), (9, 20.0)].
/// DETECTS: full metadata dumps (defaults not skipped), missing health,
///   wrong indices or serializers, pairing metadata for all-default entities.
async fn pairing_default_skipping(bk: &Backend) {
    let op = op_join(bk, OP).await;
    let rows: [(&str, &str, [f64; 3], Option<Vec<(u8, MetaValue)>>); 4] = [
        (
            "pig",
            "{NoAI:1b}",
            PIG,
            Some(vec![(9, MetaValue::Float(10.0)), (15, MetaValue::Byte(1))]),
        ),
        ("tnt", "{}", [3.5, 64.0, 4.5], None),
        (
            "tnt",
            "{fuse:40s}",
            [3.5, 64.0, 7.5],
            Some(vec![(8, MetaValue::Int(40))]),
        ),
        (
            "armor_stand",
            "{Invisible:1b,NoGravity:1b}",
            [3.5, 64.0, -3.5],
            Some(vec![
                (0, MetaValue::Byte(0x20)),
                (5, b(true)),
                (9, MetaValue::Float(20.0)),
            ]),
        ),
    ];
    for (kind, nbt, pos, want) in rows {
        let mark = op.mark();
        let id = summon(bk, &op, &op, kind, pos, nbt).await;
        let ev = op.events_since(mark);
        assert_eq!(
            pairing_data(&ev, id),
            want,
            "{kind} {nbt}: pairing metadata = getNonDefaultValues():\n{}",
            quiet(&ev)
        );
    }
    op.assert_healthy();
}

/// VANILLA: `world/entity/Entity.java` `load`: `CustomName`
///   (`ComponentSerialization.CODEC`), `CustomNameVisible`, `Silent`,
///   `NoGravity`, `Glowing` (`setGlowingTag` → `setSharedFlag(6, ...)`),
///   `TicksFrozen`; indices 2, 3, 4, 5, 0 (bit 6 = 0x40), 7.
/// EXPECT: pig summoned with all of them (plus NoAI) pairs with exactly
///   [(0, 0x40), (2, "Bob"), (3, true), (4, true), (5, true), (7, 100),
///   (9, 10.0), (15, 1)] in that (id) order.
/// DETECTS: NBT fields not synced on spawn, glowing on the wrong bit, name
///   as a plain string serializer, unordered or duplicated entries.
async fn base_fields_from_nbt(bk: &Backend) {
    let op = op_join(bk, OP).await;
    let mark = op.mark();
    let id = summon(
        bk,
        &op,
        &op,
        "pig",
        PIG,
        "{NoAI:1b,Glowing:1b,Silent:1b,NoGravity:1b,CustomName:\"Bob\",CustomNameVisible:1b,TicksFrozen:100}",
    )
    .await;
    let ev = op.events_since(mark);
    let data = pairing_data(&ev, id)
        .unwrap_or_else(|| panic!("pig pairing has no SetEntityData:\n{}", quiet(&ev)));
    let idx: Vec<u8> = data.iter().map(|(k, _)| *k).collect();
    assert_eq!(
        idx,
        [0, 2, 3, 4, 5, 7, 9, 15],
        "indices in id order:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        opt_text(&data[1].1),
        Some(Some("Bob".into())),
        "custom name"
    );
    let rest: Vec<_> = data.iter().filter(|(k, _)| *k != 2).cloned().collect();
    assert_eq!(
        rest,
        vec![
            (0, MetaValue::Byte(0x40)),
            (3, b(true)),
            (4, b(true)),
            (5, b(true)),
            (7, MetaValue::Int(100)),
            (9, MetaValue::Float(10.0)),
            (15, MetaValue::Byte(1)),
        ],
        "pairing metadata:\n{}",
        quiet(&ev)
    );
    op.assert_healthy();
}

/// VANILLA: `Entity.load` stores `Fire` in `remainingFireTicks` without
///   touching the flag; `Entity.baseTick` decrements it (no damage unless
///   `% 20 == 0`) and then `setSharedFlagOnFire(remainingFireTicks > 0)`
///   (bit 0). `LivingEntity.aiStep` "freezing": outside powder snow
///   `setTicksFrozen(max(0, ticksFrozen - 2))` every tick.
/// EXPECT: pig {Fire:3s}: no flag in pairing; step 1 → flags 0x01; steps 2
///   → nothing; step 3 → flags 0x00. pig {Fire:1s} (boundary): no flag packet
///   in 3 steps. pig {TicksFrozen:5}: index 7 goes 3, 1, 0 on steps 1-3,
///   then nothing on step 4.
/// DETECTS: flag set on load, flag lagging/leading by a tick, fire never
///   ending, frost not decaying by 2 or decaying below zero.
async fn fire_flag_and_frost_decay(bk: &Backend) {
    let op = op_join(bk, OP).await;
    let fire3 = summon(bk, &op, &op, "pig", PIG, "{NoAI:1b,Fire:3s}").await;
    let fire1 = summon(bk, &op, &op, "pig", [3.5, 64.0, 4.5], "{NoAI:1b,Fire:1s}").await;
    let frost = summon(
        bk,
        &op,
        &op,
        "pig",
        [3.5, 64.0, -3.5],
        "{NoAI:1b,TicksFrozen:5}",
    )
    .await;
    let flags = |d: &[Vec<(u8, MetaValue)>]| -> Vec<MetaValue> {
        d.iter()
            .flat_map(|v| v.iter().filter(|(k, _)| *k == 0).map(|(_, x)| x.clone()))
            .collect()
    };
    let frozen = |d: &[Vec<(u8, MetaValue)>]| -> Vec<MetaValue> {
        d.iter()
            .flat_map(|v| v.iter().filter(|(k, _)| *k == 7).map(|(_, x)| x.clone()))
            .collect()
    };
    let mut seen = Vec::new();
    for step in 1..=4 {
        let mark = op.mark();
        bk.tick(1).await;
        bk.quiet().await;
        let ev = op.events_since(mark);
        seen.push((
            flags(&data_packets(&ev, fire3)),
            flags(&data_packets(&ev, fire1)),
            frozen(&data_packets(&ev, frost)),
        ));
        let _ = step;
    }
    let want = vec![
        (vec![MetaValue::Byte(1)], vec![], vec![MetaValue::Int(3)]),
        (vec![], vec![], vec![MetaValue::Int(1)]),
        (vec![MetaValue::Byte(0)], vec![], vec![MetaValue::Int(0)]),
        (vec![], vec![], vec![]),
    ];
    assert_eq!(
        seen, want,
        "per step: (Fire:3 flags, Fire:1 flags, TicksFrozen:5 index 7)"
    );
    op.assert_healthy();
}

/// VANILLA: `server/commands/data/DataCommands.java` `mergeData`: the merged
///   tag equal to the old one fails with `commands.data.merge.failed`;
///   otherwise `EntityDataAccessor.setData` → `Entity.load(merged)`;
///   `SynchedEntityData.set` marks only changed values dirty and
///   `ServerEntity.sendDirtyEntityData` sends `packDirty()` (dirty values in
///   id order) once.
/// EXPECT for a NoAI pig: {CustomName:"Alice"} → one packet [(2, "Alice")];
///   {CustomNameVisible:1b,Silent:1b,NoGravity:1b} → one packet [(3, true),
///   (4, true), (5, true)]; {Glowing:1b} → [(0, 0x40)]; {Glowing:1b} again
///   → `commands.data.merge.failed` and no packet; {CustomName:"Alice",
///   Glowing:0b} → [(0, 0)] only.
/// DETECTS: resending every field after a merge, missing deltas, packets for
///   an unchanged merge.
async fn data_merge_deltas(bk: &Backend) {
    let op = op_join(bk, OP).await;
    let id = summon(bk, &op, &op, "pig", PIG, "{NoAI:1b}").await;
    bk.quiet().await;
    let merge = |nbt: &str| format!("data merge entity {PIG_SEL} {nbt}");
    let ok = "commands.data.entity.modified";
    let ev = cmd(bk, &op, &merge("{CustomName:\"Alice\"}"), ok).await;
    let d = data_packets(&ev, id);
    assert_eq!(d.len(), 1, "one packet for the name:\n{}", quiet(&ev));
    assert_eq!(d[0].len(), 1, "only index 2:\n{}", quiet(&ev));
    assert_eq!(
        (d[0][0].0, opt_text(&d[0][0].1)),
        (2, Some(Some("Alice".into())))
    );
    let ev = cmd(
        bk,
        &op,
        &merge("{CustomNameVisible:1b,Silent:1b,NoGravity:1b}"),
        ok,
    )
    .await;
    assert_eq!(
        data_packets(&ev, id),
        vec![vec![(3, b(true)), (4, b(true)), (5, b(true))]],
        "three flags in one packet:\n{}",
        quiet(&ev)
    );
    let ev = cmd(bk, &op, &merge("{Glowing:1b}"), ok).await;
    assert_eq!(
        data_packets(&ev, id),
        vec![vec![(0, MetaValue::Byte(0x40))]],
        "glowing bit:\n{}",
        quiet(&ev)
    );
    let ev = cmd(
        bk,
        &op,
        &merge("{Glowing:1b}"),
        "commands.data.merge.failed",
    )
    .await;
    assert_eq!(
        data_packets(&ev, id),
        Vec::<Vec<_>>::new(),
        "unchanged merge"
    );
    let ev = cmd(bk, &op, &merge("{CustomName:\"Alice\",Glowing:0b}"), ok).await;
    assert_eq!(
        data_packets(&ev, id),
        vec![vec![(0, MetaValue::Byte(0))]],
        "only the cleared flag:\n{}",
        quiet(&ev)
    );
    op.assert_healthy();
}

/// VANILLA: `world/entity/LivingEntity.java`: `onEffectAdded` /
///   `onEffectsRemoved` set `effectsDirty`; `tickEffects` (entity tick) then
///   runs `updateInvisibilityStatus` (`setInvisible(hasEffect(INVISIBILITY))`,
///   `DATA_EFFECT_PARTICLES` = particles of VISIBLE effects, ambience) and
///   `updateGlowingStatus` (`isCurrentlyGlowing` = has GLOWING → bit 6).
///   `server/commands/EffectCommands` `... true` hides particles.
///   `MobEffect` default particle: `ColorParticleOption(ENTITY_EFFECT,
///   ARGB.color(255, color))`; invisibility colour 16185078
///   (`MobEffects.INVISIBILITY`).
///   `areAllEffectsAmbient` is true when no effect is both visible and
///   non-ambient (an all-hidden set counts as ambient), and only
///   `updateSynchronizedMobEffectParticles` (non-empty effect set) writes
///   index 11, so clearing the last effect leaves it at true.
/// EXPECT for a NoAI pig, exactly one SetEntityData from each command through
///   one tick: glowing (hidden) → [(0, 0x40), (11, true)]; invisibility
///   (hidden) → [(0, 0x60)]; clear glowing → [(0, 0x20)]; clear invisibility
///   → [(0, 0x00)] (ambience stays true); invisibility with particles →
///   [(0, 0x20), (10, [entity_effect 0xFFF6F6F6]), (11, false)].
/// LIMITS: the window spans the command and one tick, not the tick alone:
///   the stock witness received the update before its `tick step`
///   completed (see the area doc, ENV note), so the tick of arrival is not
///   asserted.
/// DETECTS: glowing/invisibility flags missing for mobs, flags set without
///   the effect tick, hidden effects producing particles, flags not cleared.
async fn effect_glowing_invisibility_mob(bk: &Backend) {
    let op = op_join(bk, OP).await;
    let id = summon(bk, &op, &op, "pig", PIG, "{NoAI:1b}").await;
    bk.tick(1).await;
    bk.quiet().await;
    let give = "commands.effect.give.success.single";
    let clear = "commands.effect.clear.specific.success.single";
    let t = MetaValue::Bool(true);
    let steps: [(String, &str, Vec<(u8, MetaValue)>); 5] = [
        (
            format!("effect give {PIG_SEL} minecraft:glowing 100 0 true"),
            give,
            vec![(0, MetaValue::Byte(0x40)), (11, t.clone())],
        ),
        (
            format!("effect give {PIG_SEL} minecraft:invisibility 100 0 true"),
            give,
            vec![(0, MetaValue::Byte(0x60))],
        ),
        (
            format!("effect clear {PIG_SEL} minecraft:glowing"),
            clear,
            vec![(0, MetaValue::Byte(0x20))],
        ),
        (
            format!("effect clear {PIG_SEL} minecraft:invisibility"),
            clear,
            vec![(0, MetaValue::Byte(0))],
        ),
        (
            format!("effect give {PIG_SEL} minecraft:invisibility 100 0"),
            give,
            vec![],
        ),
    ];
    for (i, (command, key, want)) in steps.into_iter().enumerate() {
        let before = op.mark();
        cmd(bk, &op, &command, key).await;
        bk.tick(1).await;
        bk.quiet().await;
        let got = data_packets(&op.events_since(before), id);
        if i < 4 {
            assert_eq!(
                got,
                vec![want],
                "data from `/{command}` through the next tick"
            );
            continue;
        }
        assert_eq!(
            got.len(),
            1,
            "one packet after a visible invisibility: {got:?}"
        );
        let g = &got[0];
        assert_eq!(g.len(), 3, "flags, particles, ambience: {got:?}");
        assert_eq!(g[0], (0, MetaValue::Byte(0x20)), "{got:?}");
        assert_eq!(
            g[2],
            (11, MetaValue::Bool(false)),
            "a visible effect is not ambient: {got:?}"
        );
        match &g[1] {
            (10, MetaValue::Particles(p)) => {
                assert_eq!(p.len(), 1, "{got:?}");
                assert_eq!(
                    (p[0].name(), p[0].data.clone()),
                    ("entity_effect", vec![0xFF, 0xF6, 0xF6, 0xF6]),
                    "invisibility particle colour ARGB(255, 16185078)"
                );
            }
            other => panic!("expected (10, [entity_effect]), got {other:?} in {got:?}"),
        }
    }
    op.assert_healthy();
}

/// VANILLA: as above for a player; players tick while the server is frozen
///   (`ServerPlayer.tick` runs from the connection), and `sendDirtyEntityData`
///   uses `sendToTrackingPlayersAndSelf`.
/// EXPECT: `/effect give @s glowing 100 0 true` by the operator: the watcher
///   and the operator itself both receive index 0 with bit 0x40 set for the
///   operator, and no index 10 (hidden particles).
/// DETECTS: glowing only visible to others or only to self, particle list
///   sent for hidden effects.
async fn effect_glowing_player(bk: &Backend) {
    let op = op_join(bk, OP).await;
    let w = watcher(bk, "SyncWatch").await;
    let me = op.entity();
    let (mo, mw) = (op.mark(), w.mark());
    cmd(
        bk,
        &op,
        "effect give @s minecraft:glowing 100 0 true",
        "commands.effect.give.success.single",
    )
    .await;
    let check = |c: &Client, mark: usize, who: &str| {
        let ev = c.events_since(mark);
        let d = data_packets(&ev, me);
        assert!(
            d.iter()
                .flatten()
                .any(|(k, v)| *k == 0 && matches!(v, MetaValue::Byte(x) if x & 0x40 != 0)),
            "{who}: SetEntityData for the operator with glowing bit 0x40:\n{}",
            quiet(&ev)
        );
        assert!(
            !d.iter().flatten().any(|(k, _)| *k == 10),
            "{who}: hidden effect sends no particle list: {d:?}"
        );
    };
    wait(bk, &w, mw, 10, "watcher sees the glowing bit", |ev| {
        data_packets(ev, me)
            .iter()
            .flatten()
            .any(|(k, v)| *k == 0 && matches!(v, MetaValue::Byte(x) if x & 0x40 != 0))
    })
    .await;
    check(&w, mw, "watcher");
    check(&op, mo, "self");
    let _ = vanilla::entity_type("player");
    op.assert_healthy();
    w.assert_healthy();
}

sync_cases! {
    pairing_metadata_contains_only_non_default_values: pairing_default_skipping();
    summon_nbt_base_fields_pair_in_index_order: base_fields_from_nbt();
    fire_flag_follows_remaining_fire_and_frost_decays_by_two: fire_flag_and_frost_decay();
    data_merge_entity_sends_only_changed_values: data_merge_deltas();
    effect_glowing_and_invisibility_set_mob_flags_on_effect_tick: effect_glowing_invisibility_mob();
    effect_glowing_on_player_reaches_self_and_watcher: effect_glowing_player();
}

#[allow(dead_code)]
fn _unused(_: Cb) {}
