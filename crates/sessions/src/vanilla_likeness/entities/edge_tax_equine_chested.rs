//! `edge_tax_equine` CHESTED-FAMILY rows (donkey/mule/llama) — the
//! species-specific jump-sound matrix + the llama saddle-tag gate (C1),
//! the chest-equip tamed gate + the three equip sounds (C2) and the
//! chest-block death drop (C3). Status: AWAITING VALIDATION.
//!
//! The full wire-shape inventory lives in `edge_tax_equine_support`.
//! Dedup citations: donkey/mule BREEDING is `edge_breed2`
//! (`equine_cross_breeding_mule_and_donkey`,
//! `mule_and_hybrid_breeding_impossible`) — CITED, not re-pinned; the
//! donkey/mule/llama loot TABLES are the `edge_loot2` data catalog —
//! CITED; the horse/donkey/mule ambient-sound registries are a named
//! gap of the `edge_sounds` slice (G16 covered cow/pig only) — recorded
//! in the area doc, not authored here.

use super::edge_tax_equine_support::*;
use crate::vanilla_likeness::harness::Event;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::vanilla;

const OP_CJ: &str = "TaxEqChestJ";
const OP_CE: &str = "TaxEqChestE";
const OP_CD: &str = "TaxEqChestD";

/// Wild-tick settle after a summon (the `edge_tame2` pattern).
const SETTLE: u64 = 2;

/// The saddle equipment NBT shared by the C1 phases (`equipment` map key —
/// LivingEntity.java:856 `EntityEquipment.CODEC`; `saddle` slot name —
/// EquipmentSlot.java:14,21; the item stack shape `{id,count}`).
const SADDLED: &str = "equipment:{saddle:{id:\"minecraft:saddle\",count:1}}";

/// VANILLA: the species-specific ridden-jump SOUND of the chested family,
/// plus the llama's saddle-TAG gate.
/// (1) `handleStartJump` (AbstractHorse.java:937-941) ends with
/// `playJumpSound()`. The horse-family base plays `entity.horse.jump` at
/// volume 0.4F / pitch 1.0F (826-828 — exact literals). Donkey overrides
/// it with `entity.donkey.jump` (Donkey.java:52-55, same 0.4/1.0 shape);
/// Mule with `entity.mule.jump` (Mule.java:45-48). The Llama has NO
/// override — but the llama can NEVER reach this path:
/// (2) the jump packet needs `canJump()` = `isSaddled()`
/// (AbstractHorse.java:932-934) = `hasItemInSlot(SADDLE) &&
/// isEquippableInSlot(item, SADDLE)` (Mob.java:925-935);
/// `isEquippableInSlot` (LivingEntity.java:4245-4249) additionally
/// requires `equippable.canBeEquippedBy(typeHolder)` (Equippable.java:
/// 113-115) — and the saddle's allowedEntities is the
/// `minecraft:can_equip_saddle` tag
/// (`data/minecraft/tags/entity_type/can_equip_saddle.json`: horse,
/// skeleton_horse, zombie_horse, donkey, mule, pig, strider, camel,
/// camel_husk, nautilus, zombie_nautilus — **llama/trader_llama are NOT
/// members**). So a llama — even with the saddle item loaded through the
/// `equipment` NBT (which loads WITHOUT validation,
/// LivingEntity.java:856) — is never `isSaddled()`: `getControllingPassenger`
/// (AbstractHorse.java:1005-1017) returns the Entity default null
/// (Entity.java:3878-3880), `getControlledVehicle()`
/// (Entity.java:4029-4031) is null, and the START_RIDING_JUMP handler's
/// `instanceof PlayerRideableJumping` test fails
/// (ServerGamePacketListenerImpl.java:2000-2008) → total silence.
/// (3) The rearing flag: `standIfPossible` (731-736) requires
/// `canPerformRearing()` — true for donkey/mule (the AbstractHorse base
/// 359-361) → FLAG_STANDING 0x20 for standCounter 20 (615-617, 716-720).
/// The llama override is FALSE (Llama.java:256-258) — but for the llama
/// the flag question is MOOT (the gate above kills the path earlier);
/// the C1 llama leg pins the silence, and the dead
/// `playJumpSound` inheritance is recorded, not asserted.
/// PATH: one op player, three sequential phases (donkey → mule → llama),
/// each: summon `{Tame:1b,NoAI:1b,equipment:saddle}` → mount → data=1
/// riding-jump packet → sound + flag windows → shift dismount.
/// EXPECT: donkey: exactly one `entity.donkey.jump` (0.4/1.0) + 0x20 set
/// then clear; mule: exactly one `entity.mule.jump` (0.4/1.0) + 0x20 set
/// then clear; llama: the tracking-start equipment packet DOES carry the
/// saddle (the item is really in the slot — the precondition proof) but
/// the data=1 packet produces ZERO jump sounds and ZERO 0x20 reports.
/// WHY: the two positive sounds are the override call-site literals; the
/// llama silence is the conjunctive gate chain's result for a type outside
/// the saddle tag. The three phases share one packet builder and one
/// geometry — the species is the only variable, which is what makes the
/// llama negative meaningful (the same packet jumps the donkey/mule).
/// DETECTS: a missing species override (the llama-style base sound on a
/// donkey), a saddle gate that ignores the allowedEntities tag (the llama
/// jumps), a wrong jump-sound volume/pitch, a standing flag that never
/// sets or never clears.
/// LIMITS: the client's jump-charge UI is out of scope (the server
/// contract is the `data > 0` gate); NoAI fixtures (the jump path is
/// packet-driven); the shift dismount between phases uses the Input shift
/// bit 0x20 (Input.java:24,36 → Player.rideTick 436-443 — the tame2
/// pattern) and the next phase's interact resets the shift state
/// (handleInteract 2133 — tame2 trap 10).
/// Raw jump-family sound scan over one event window — NO registry lookup.
/// WHY: `entity.llama.jump` DOES NOT EXIST in SoundEvents (the llama
/// inherits `AbstractHorse.playJumpSound` = entity.horse.jump — a DEAD
/// inheritance, unreachable for llamas because the can_equip_saddle tag
/// excludes them), and `vanilla::sound` PANICS on a name the registry
/// lacks (vanilla.rs:12-17). The 26.3 sound packets are inline-string
/// encoded (`inline` = "minecraft:<name>"), so an inline scan catches any
/// name in the jump family; the three EXISTING jump-sound registry ids
/// (horse/donkey/mule) cover the registry-id encoding too. A superset
/// scan is the conservative direction for a SILENCE assertion.
fn jump_sound_names(ev: &[Event]) -> Vec<String> {
    let ids = [
        vanilla::sound("entity.horse.jump"),
        vanilla::sound("entity.donkey.jump"),
        vanilla::sound("entity.mule.jump"),
    ];
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Sound { sound, inline, .. } | Cb::SoundEntity { sound, inline, .. } => {
                let inline_hit = inline.as_deref().is_some_and(|s| s.contains(".jump"));
                if inline_hit || ids.contains(sound) {
                    Some(
                        inline
                            .clone()
                            .unwrap_or_else(|| format!("<registry id {sound}>")),
                    )
                } else {
                    None
                }
            }
            _ => None,
        })
        .collect()
}

async fn sc_chested_jump_sound_matrix_and_llama_saddle_gate(b: &Backend) {
    let a = rig(b, OP_CJ, [2.5, 64.0, 0.5]).await;
    inventory(b, &a, OP_CJ, &[]).await; // empty hand — tame2 trap 18.
    let rider = a.entity();

    // ---- Phase 1: donkey → entity.donkey.jump + rearing flag. ----
    let nbt = format!("{{Tame:1b,NoAI:1b,{SADDLED}}}");
    let (_, donkey, _, _) = summon_wait_frac(b, &a, "donkey", [4.0, 64.0, 0.5], &nbt).await;
    steps(b, SETTLE).await;
    let m1 = a.mark();
    poke(b, &a, donkey).await;
    await_passengers(
        b,
        &a,
        m1,
        donkey,
        &[rider],
        20,
        "phase 1: the mount onto the saddled donkey",
    )
    .await;
    let mj1 = a.mark();
    a.send(out::player_command(rider, START_RIDING_JUMP, 1));
    await_event(
        b,
        &a,
        mj1,
        20,
        "phase 1: the entity.donkey.jump sound",
        |ev| !sounds_named(ev, "entity.donkey.jump").is_empty(),
    )
    .await;
    steps(b, 3).await;
    let ev1 = a.events_since(mj1);
    assert_one_sound_exact(
        &ev1,
        "entity.donkey.jump",
        0.4,
        1.0,
        "the donkey ridden jump",
    );
    assert!(
        sounds_named(&ev1, "entity.horse.jump").is_empty(),
        "vanilla: the donkey override replaces the base sound — no \
         entity.horse.jump may appear (Donkey.java:52-55):\n{}",
        fmt_events(&ev1)
    );
    assert!(
        meta_reports(&ev1, donkey, IDX_FLAGS)
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Byte(f) if f & FLAG_STANDING != 0)),
        "vanilla: the donkey (canPerformRearing true — AbstractHorse.java \
         359-361) arms the standing flag:\n{}",
        fmt_events(&ev1)
    );
    bulk_steps(b, 25, 25).await;
    assert_eq!(
        horse_flags(&a, donkey).unwrap_or(0) & FLAG_STANDING,
        0,
        "vanilla: the donkey standing flag clears after standCounter 20"
    );
    // Shift dismount (the tame2 pattern).
    let md1 = a.mark();
    a.send_all(vec![out::player_input(0x20), out::client_tick_end()]);
    await_passengers(b, &a, md1, donkey, &[], 20, "phase 1: the shift dismount").await;

    // ---- Phase 2: mule → entity.mule.jump + rearing flag. ----
    let (_, mule, _, _) = summon_wait_frac(b, &a, "mule", [5.5, 64.0, 0.5], &nbt).await;
    steps(b, SETTLE).await;
    let m2 = a.mark();
    poke(b, &a, mule).await;
    await_passengers(
        b,
        &a,
        m2,
        mule,
        &[rider],
        20,
        "phase 2: the mount onto the saddled mule",
    )
    .await;
    let mj2 = a.mark();
    a.send(out::player_command(rider, START_RIDING_JUMP, 1));
    await_event(
        b,
        &a,
        mj2,
        20,
        "phase 2: the entity.mule.jump sound",
        |ev| !sounds_named(ev, "entity.mule.jump").is_empty(),
    )
    .await;
    steps(b, 3).await;
    let ev2 = a.events_since(mj2);
    assert_one_sound_exact(&ev2, "entity.mule.jump", 0.4, 1.0, "the mule ridden jump");
    assert!(
        sounds_named(&ev2, "entity.horse.jump").is_empty()
            && sounds_named(&ev2, "entity.donkey.jump").is_empty(),
        "vanilla: the mule override replaces the base AND the donkey \
         sounds (Mule.java:45-48):\n{}",
        fmt_events(&ev2)
    );
    assert!(
        meta_reports(&ev2, mule, IDX_FLAGS)
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Byte(f) if f & FLAG_STANDING != 0)),
        "vanilla: the mule arms the standing flag (base canPerformRearing):\n{}",
        fmt_events(&ev2)
    );
    bulk_steps(b, 25, 25).await;
    assert_eq!(
        horse_flags(&a, mule).unwrap_or(0) & FLAG_STANDING,
        0,
        "vanilla: the mule standing flag clears after standCounter 20"
    );
    let md2 = a.mark();
    a.send_all(vec![out::player_input(0x20), out::client_tick_end()]);
    await_passengers(b, &a, md2, mule, &[], 20, "phase 2: the shift dismount").await;

    // ---- Phase 3: llama → the saddle-tag gate: total silence. ----
    let nbt_l = format!("{{Tame:1b,NoAI:1b,{SADDLED}}}");
    let (_, llama, _, _) = summon_wait_frac(b, &a, "llama", [7.0, 64.0, 0.5], &nbt_l).await;
    steps(b, SETTLE).await;
    // The equipment precondition POSITIVELY: the saddle item IS in the
    // slot (the NBT loaded it) — the gate fails at canBeEquippedBy, not
    // at the item level.
    let ev_pre = a.events_since(0);
    let equip = ev_pre
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::Equipment { id, slots } if *id == llama => Some(slots.clone()),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: the llama #{llama} must sync the loaded \
                 saddle at tracking start (ServerEntity.java:353+):\n{}",
                fmt_events(&ev_pre)
            )
        });
    assert!(
        equip
            .iter()
            .any(|(slot, st)| *slot == 7 && st.name() == "saddle"),
        "vanilla: the equipment report carries the saddle item in slot 7 \
         (got {equip:?}) — the llama gate is the TAG, not the item"
    );
    let m3 = a.mark();
    poke(b, &a, llama).await;
    await_passengers(
        b,
        &a,
        m3,
        llama,
        &[rider],
        20,
        "phase 3: the mount onto the 'saddled' llama",
    )
    .await;
    let mj3 = a.mark();
    a.send(out::player_command(rider, START_RIDING_JUMP, 1));
    bulk_steps(b, 25, 25).await;
    let ev3 = a.events_since(mj3);
    assert!(
        jump_sound_names(&ev3).is_empty(),
        "vanilla: the llama is OUTSIDE the can_equip_saddle tag → \
         isSaddled() false → canJump() false → getControlledVehicle() \
         null → the data=1 packet is a NO-OP: no jump sound of any kind \
         may appear (the inherited entity.horse.jump path is unreachable \
         for llamas in this build — and entity.llama.jump does not exist \
         in SoundEvents at all):\n{}",
        fmt_events(&ev3)
    );
    assert!(
        meta_reports(&ev3, llama, IDX_FLAGS)
            .iter()
            .all(|(_, v)| !matches!(v, MetaValue::Byte(f) if f & FLAG_STANDING != 0)),
        "vanilla: no standing-flag report for the gated llama jump:\n{}",
        fmt_events(&ev3)
    );
    a.assert_healthy();
}

/// VANILLA: the chest-equip interaction + its tamed gate + the three
/// species sounds. `AbstractChestedHorse.mobInteract` (161-187): the food
/// branch runs FIRST (168-170 — a chest is not food), then
/// `!isTamed() → makeMad()` + RETURN (172-175), then
/// `!hasChest() && itemStack.is(Items.CHEST)` → `equipChest` (177-180):
/// `setChest(true)` + `playChestEquipsSound()` + `itemStack.consume(1,
/// player)` + `createInventory()` (189-194). The equip sound is
/// species-specific at volume 1.0 with pitch `(rand-rand)*0.2 + 1.0` ∈
/// (0.8, 1.2): base `entity.donkey.chest` (AbstractChestedHorse.java:
/// 201-203), `entity.mule.chest` (Mule.java:50-53), `entity.llama.chest`
/// (Llama.java:291-293). The chest flag is index 19 BOOLEAN
/// (AbstractChestedHorse.java:37, 56-59) — synced, so the equip flips it
/// on the wire. The makeMad negative plays `entity.donkey.angry` at
/// volume 0.8 (AbstractHorse.getSoundVolume 419-421) / adult voice pitch
/// (0.8, 1.2) (LivingEntity.getVoicePitch 2457-2459 — the tame2 trap-12
/// adult-variant precedent) + the 0x20 standing flag — WITHOUT consuming
/// the chest and WITHOUT the chest flag.
/// PATH: one op player holding 4 chests; four sequential phases — tamed
/// donkey, tamed mule, tamed llama (each: interact → sound + index-19
/// true + consumed) + the untamed donkey negative (interact → angry
/// sound + 0x20 + NOT consumed + no index-19 report).
/// EXPECT: per tamed phase: exactly one species chest sound (1.0/(0.8,
/// 1.2)), the index-19 report True, the player slot count decremented
/// (fresh refresh read); the negative: exactly one `entity.donkey.angry`
/// (0.8/(0.8,1.2)), 0x20 set (fresh read), slot count UNCHANGED, no
/// index-19 report for that donkey.
/// WHY: the consumption + flag + sound are the equipChest call-site
/// facts; the negative's two positives (angry sound + standing flag) are
/// the within-scenario proof that the interact REACHED the mob and took
/// the makeMad branch — the silence on index 19 is the gate, not a dead
/// fixture.
/// DETECTS: a chest equip that works on an untamed animal (the tamed
/// gate dropped), the wrong species sound (a missing override), a chest
/// that is not consumed, a chest flag that never syncs, a makeMad refusal
/// that consumes.
/// LIMITS: the chest inventory SIZE scaling (llama strength columns × 3
/// slots — AbstractChestedHorse.java:206-208, Llama.java:296-298,
/// AbstractMountInventoryMenu.java:91-93) is menu-open-only (secondary
/// use — the harness interact writes `usingSecondaryAction = false`,
/// tame2 trap 10) — source-traced in the support inventory, NOT asserted;
/// the food-branch precedence (a chest is not `llama_food`/`horse_food`)
/// is implied by the tag data (llama_food.json = wheat/hay_block only).
async fn sc_chest_equip_tamed_gate_and_species_sounds(b: &Backend) {
    let a = rig(b, OP_CE, [2.5, 64.0, 0.5]).await;
    inventory(b, &a, OP_CE, &[(0, "chest", 4)]).await;

    // ---- Phase 1: tamed donkey → entity.donkey.chest + flag + consume. ----
    let (_, donkey, _, _) =
        summon_wait_frac(b, &a, "donkey", [4.0, 64.0, 0.5], "{Tame:1b,NoAI:1b}").await;
    steps(b, SETTLE).await;
    let m1 = a.mark();
    poke(b, &a, donkey).await;
    steps(b, 4).await;
    let ev1 = a.events_since(m1);
    assert_one_sound_volume_range(
        &ev1,
        "entity.donkey.chest",
        1.0,
        0.8,
        1.2,
        "the tamed-donkey chest equip",
    );
    assert!(
        meta_reports(&ev1, donkey, IDX_CHEST)
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Bool(true))),
        "vanilla: equipChest sets the index-19 chest flag \
         (AbstractChestedHorse.java:189-194, 37):\n{}",
        fmt_events(&ev1)
    );
    b.refresh_inventory(&a).await;
    assert_eq!(
        slot(&a, 36).count,
        3,
        "vanilla: equipChest consumes one chest (AbstractChestedHorse.java:192)"
    );

    // ---- Phase 2: tamed mule → entity.mule.chest. ----
    let (_, mule, _, _) =
        summon_wait_frac(b, &a, "mule", [5.5, 64.0, 0.5], "{Tame:1b,NoAI:1b}").await;
    steps(b, SETTLE).await;
    let m2 = a.mark();
    poke(b, &a, mule).await;
    steps(b, 4).await;
    let ev2 = a.events_since(m2);
    assert_one_sound_volume_range(
        &ev2,
        "entity.mule.chest",
        1.0,
        0.8,
        1.2,
        "the tamed-mule chest equip",
    );
    assert!(
        meta_reports(&ev2, mule, IDX_CHEST)
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Bool(true))),
        "vanilla: the mule chest flag flips:\n{}",
        fmt_events(&ev2)
    );
    b.refresh_inventory(&a).await;
    assert_eq!(
        slot(&a, 36).count,
        2,
        "vanilla: the mule equip consumes one chest"
    );

    // ---- Phase 3: tamed llama → entity.llama.chest. ----
    let (_, llama, _, _) =
        summon_wait_frac(b, &a, "llama", [7.0, 64.0, 0.5], "{Tame:1b,NoAI:1b}").await;
    steps(b, SETTLE).await;
    let m3 = a.mark();
    poke(b, &a, llama).await;
    steps(b, 4).await;
    let ev3 = a.events_since(m3);
    assert_one_sound_volume_range(
        &ev3,
        "entity.llama.chest",
        1.0,
        0.8,
        1.2,
        "the tamed-llama chest equip",
    );
    assert!(
        meta_reports(&ev3, llama, IDX_CHEST)
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Bool(true))),
        "vanilla: the llama chest flag flips:\n{}",
        fmt_events(&ev3)
    );
    b.refresh_inventory(&a).await;
    assert_eq!(
        slot(&a, 36).count,
        1,
        "vanilla: the llama equip consumes one chest"
    );

    // ---- Phase 4 (negative): UNTAMED donkey → makeMad, no equip. ----
    let (_, wild, _, _) = summon_wait_frac(b, &a, "donkey", [4.0, 64.0, 2.0], "{NoAI:1b}").await;
    steps(b, SETTLE).await;
    let m4 = a.mark();
    poke(b, &a, wild).await;
    steps(b, 4).await;
    let ev4 = a.events_since(m4);
    assert_one_sound_volume_range(
        &ev4,
        "entity.donkey.angry",
        0.8,
        0.8,
        1.2,
        "the untamed-donkey chest refusal (makeMad — the positive trigger \
         evidence that the interact reached the mob)",
    );
    assert!(
        horse_flags(&a, wild).unwrap_or(0) & FLAG_STANDING != 0,
        "vanilla: makeMad arms the standing flag 0x20 \
         (AbstractHorse.java:738-744 → 731-736 → 716-720); flags = {:?}",
        horse_flags(&a, wild)
    );
    assert!(
        meta_reports(&ev4, wild, IDX_CHEST)
            .iter()
            .all(|(_, v)| !matches!(v, MetaValue::Bool(true))),
        "vanilla: the untamed refusal must NOT equip the chest — no \
         index-19 true report (the `!isTamed` branch returns BEFORE the \
         chest branch, AbstractChestedHorse.java:172-175):\n{}",
        fmt_events(&ev4)
    );
    b.refresh_inventory(&a).await;
    assert_eq!(
        slot(&a, 36).count,
        1,
        "vanilla: the refused chest is NOT consumed (equipChest never \
         ran — the makeMad branch returns at 174)"
    );
    a.assert_healthy();
}

/// VANILLA: the chested-family chest BLOCK drop on death.
/// `AbstractChestedHorse.dropEquipment` (79-86): `hasChest() →
/// spawnAtLocation(level, Blocks.CHEST)` + `setChest(false)` — called from
/// `LivingEntity.dropAllDeathLoot` (1649-1660) OUTSIDE the
/// `shouldDropLoot` gate (`!isBaby && MOB_DROPS` — 592-594), so the chest
/// block drops even where the loot-table leg is gated. The donkey LOOT
/// TABLE (leather 0-2 — the `edge_loot2` data-catalog row for
/// `entities/donkey`) may co-emit leather ItemEntities in the same death
/// (RNG count) — the row filters by item NAME. The death itself is a
/// `/damage 100` (generic source — DamageCommand.java:27-28, 40-43; no
/// attacker → no XP leg: `lastHurtByPlayerMemoryTime` stays 0 —
/// LivingEntity.dropExperience 1662-1666).
/// PATH: op player; summon `{ChestedHorse:true,NoAI:1b}` donkey →
/// precondition index-19 true → `/damage @e[...] 100` → bounded window.
/// EXPECT: the donkey's RemoveEntities; EXACTLY ONE ItemEntity whose
/// stack name is "chest" (the code-driven drop — once per death); any
/// co-emitted leather ItemEntities are ignored by the name filter.
/// WHY: the chest drop is unconditional-on-chest (not loot-table-driven);
/// exactly-one follows from the single `spawnAtLocation` call.
/// DETECTS: a chested death that drops no chest (the dropEquipment
/// override dropped), a double drop, a chest that only drops via the loot
/// table (the donkey table has no chest entry — the edge_loot2 catalog
/// row proves the table side), or a death that never happens.
/// LIMITS: the `setChest(false)` flag-clear report races the RemoveEntities
/// of the same tick (sendChanges ordering) — NOT asserted (the drop is
/// the contract); the leather pool RNG (0-2) is outside the assertions;
/// NoAI fixture (the death path is command-driven).
async fn sc_chested_donkey_chest_block_drop_on_death(b: &Backend) {
    let a = rig(b, OP_CD, [2.5, 64.0, 0.5]).await;
    let (_, donkey, _, _) = summon_wait_frac(
        b,
        &a,
        "donkey",
        [4.0, 64.0, 0.5],
        "{ChestedHorse:true,NoAI:1b}",
    )
    .await;
    steps(b, SETTLE).await;

    // Precondition: the chest flag is really loaded (index 19 Boolean).
    let pre = meta_reports(&a.events_since(0), donkey, IDX_CHEST);
    assert!(
        pre.iter().any(|(_, v)| matches!(v, MetaValue::Bool(true))),
        "vanilla: `{{ChestedHorse:true}}` loads the chest flag \
         (AbstractChestedHorse.java:109 → setChest 69-71 → index 19 \
         BOOLEAN 37);\n{}",
        fmt_events(&a.events_since(0))
    );

    let m = a.mark();
    cmd(
        b,
        &a,
        "damage @e[type=minecraft:donkey,limit=1] 100",
        "commands.damage.success",
    )
    .await;

    /// The item NAME of every ItemEntity AddEntity in the window (the
    /// stack rides the entity's index-8 metadata report — the
    /// `crafting/semantics::spawned_items` decode pattern).
    fn item_names(ev: &[crate::vanilla_likeness::harness::Event], item_kind: i32) -> Vec<String> {
        ev.iter()
            .filter_map(|e| match &e.pkt {
                Cb::AddEntity { id, kind, .. } if *kind == item_kind => {
                    let stack = ev.iter().find_map(|mm| match &mm.pkt {
                        Cb::EntityData { id: mid, values } if *mid == *id => {
                            values.iter().find_map(|(idx, v)| match v {
                                MetaValue::Stack(st) if *idx == 8 => Some(st.name().to_owned()),
                                _ => None,
                            })
                        }
                        _ => None,
                    });
                    stack
                }
                _ => None,
            })
            .collect()
    }

    // Bounded death + drop window (chunk 5).
    let item_kind = vanilla::entity_type("item");
    let mut chest_tick: Option<u64> = None;
    let mut removed: Option<u64> = None;
    for _ in 0..10 {
        bulk_steps(b, 5, 5).await;
        let ev = a.events_since(m);
        if chest_tick.is_none() {
            let names = item_names(&ev, item_kind);
            if let Some(pos) = names.iter().position(|n| n == "chest") {
                // The pos-th item AddEntity is the chest — recover its tick.
                let mut seen = 0;
                chest_tick = ev.iter().find_map(|e| match &e.pkt {
                    Cb::AddEntity { id, kind, .. } if *kind == item_kind => {
                        let is = seen == pos;
                        seen += 1;
                        is.then_some(e.tick)
                    }
                    _ => None,
                });
            }
        }
        if removed.is_none() {
            removed = ev.iter().find_map(|e| match &e.pkt {
                Cb::RemoveEntities { ids } if ids.contains(&donkey) => Some(e.tick),
                _ => None,
            });
        }
        if chest_tick.is_some() && removed.is_some() {
            break;
        }
    }
    let chest_at = chest_tick.unwrap_or_else(|| {
        panic!(
            "vanilla: the chested donkey's death must drop the CHEST block \
             item (AbstractChestedHorse.dropEquipment 79-86 → \
             spawnAtLocation(Blocks.CHEST), called from \
             dropAllDeathLoot LivingEntity.java:1657) within the window:\n{}",
            fmt_events(&a.events_since(m))
        )
    });
    let removed_tick = removed.expect("the loop above only exits with both, or panics above");
    // Exactly one chest drop per death (the single spawnAtLocation call);
    // leather ItemEntities from the loot table (0-2, RNG — the edge_loot2
    // catalog row for entities/donkey) are ignored by the name filter.
    let names = item_names(&a.events_since(m), item_kind);
    let chests = names.iter().filter(|n| n.as_str() == "chest").count();
    assert_eq!(
        chests, 1,
        "vanilla: exactly ONE chest ItemEntity per chested death (the \
         single spawnAtLocation — AbstractChestedHorse.java:82); items in \
         window: {names:?}"
    );
    assert!(
        removed_tick >= chest_at.saturating_sub(2),
        "internal: the removal ({removed_tick}) and the chest drop \
         ({chest_at}) belong to the same death"
    );
    a.assert_healthy();
}

dual! {
    chested_jump_sound_matrix_and_llama_saddle_gate / stock_chested_jump_sound_matrix_and_llama_saddle_gate => sc_chested_jump_sound_matrix_and_llama_saddle_gate();
    chest_equip_tamed_gate_and_species_sounds / stock_chest_equip_tamed_gate_and_species_sounds => sc_chest_equip_tamed_gate_and_species_sounds();
    chested_donkey_chest_block_drop_on_death / stock_chested_donkey_chest_block_drop_on_death => sc_chested_donkey_chest_block_drop_on_death();
}
