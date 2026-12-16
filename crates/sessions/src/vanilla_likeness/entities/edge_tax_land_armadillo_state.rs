//! `edge_tax_land_armadillo` STATE rows — the ARMADILLO_STATE wire
//! contract, the NBT state load, the first-tick unroll of a summoned
//! scared armadillo, the exact-tick shed scute, and the
//! attack→roll→scared→reduced-hurt chain. Status: AWAITING VALIDATION.
//!
//! The full wire-index inventory, the loot tables and the SmolMC mask
//! class live in `edge_tax_land_armadillo_support` and are repeated per
//! test in the VANILLA blocks below.

use super::edge_spawn_support::summon;
use super::edge_tax_land_armadillo_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{MetaValue, out};

const OP_PAIR: &str = "TaxLaArPair";
const OP_UNROLL: &str = "TaxLaArUnroll";
const OP_SHED: &str = "TaxLaArShed";
const OP_ATTACK: &str = "TaxLaArAtk";

/// All index-`IDX_STATE` rows of one entity: (tick, value). The wire
/// value is an INT (the idMapper STREAM_CODEC VarInt —
/// `Armadillo.java:433`, `EntityDataSerializers.java:126`; stock-verified
/// `(18, Int(1))`, gate3 log).
fn state_rows(ev: &[crate::vanilla_likeness::harness::Event], id: i32) -> Vec<(u64, i8)> {
    meta_reports(ev, id, IDX_STATE)
        .into_iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Int(x) => Some((t, x as i8)),
            _ => None,
        })
        .collect()
}

/// VANILLA: the `state` NBT load pairs the loaded enum id on the wire.
/// `Armadillo.readAdditionalSaveData` (`Armadillo.java:267-273`):
/// `state` via `ArmadilloState.CODEC` (`StringRepresentable.fromEnum`,
/// `:431`; names "idle"/"rolling"/"scared"/"unrolling" `:406-424`) →
/// `switchToState` (`:115-117` — `entityData.set`). The wire value is the
/// enum `id` (`:404-429`: IDLE 0, ROLLING 1, SCARED 2, UNROLLING 3) via
/// `EntityDataSerializers.ARMADILLO_STATE` (`:70,96`;
/// `EntityDataSerializers.java:126` = the idMapper STREAM_CODEC `:433`)
/// at index **18** (Entity 0-7 + LivingEntity 8-14 + Mob 15 + AgeableMob
/// 16-17 + the one Armadillo define — `Animal.java` defines none). A
/// `/summon` with NBT skips `finalizeSpawn` (tame2 trap 5 —
/// `SummonCommand.java:41-46`), so the loaded state pairs as-is. The
/// default IDLE is OMITTED (`ServerEntity.java:97` non-default-only).
/// PATH: op player; per row `/summon minecraft:armadillo <pos> {state:...}`;
/// the FIRST index-18 row of the pairing bundle must carry the id (the
/// first entity tick may append a rollOut row 0 — only the FIRST row is
/// the load contract); the idle row must NEVER sync index 18 in the window.
/// EXPECT: rolling→1, scared→2, unrolling→3; idle→no index-18 row within
/// 3 ticks.
/// WHY: the pairing bundle ships every non-default accessor value at
/// tracking start (`ServerEntity.java:97,331-352`).
/// DETECTS: wrong enum-id mapping, wrong index, dirty-flag leaks (idle
/// syncing), NBT state silently ignored.
/// LIMITS: the post-pair state CHANGES (rollOut) are the S2 row's
/// contract, not this one.
async fn sc_armadillo_state_nbt_pairing_matrix(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_PAIR, [8.5, 64.0, 8.5]).await;
    let rows: [(&str, Option<i8>); 4] = [
        (r#"{state:"rolling"}"#, Some(STATE_ROLLING)),
        (r#"{state:"scared"}"#, Some(STATE_SCARED)),
        (r#"{state:"unrolling"}"#, Some(STATE_UNROLLING)),
        (r#"{state:"idle"}"#, None),
    ];
    for (i, (nbt, want)) in rows.into_iter().enumerate() {
        let pos = [10.5 + 2.0 * i as f64, 64.0, 10.5];
        let m = a.mark();
        let s = summon(b, &a, "armadillo", pos, nbt).await;
        match want {
            Some(w) => {
                let ev = await_event(
                    b,
                    &a,
                    m,
                    3,
                    &format!("the first index-{IDX_STATE} row of {nbt}"),
                    |ev| !state_rows(ev, s.id).is_empty(),
                )
                .await;
                let first = state_rows(&ev, s.id).into_iter().next().unwrap();
                assert_eq!(
                    first.1,
                    w,
                    "vanilla: {nbt} must pair index {IDX_STATE} = {w} (ArmadilloState id — \
                     Armadillo.java:404-429), got {first:?}:\n{}",
                    fmt_events(&ev)
                );
            }
            None => {
                steps(b, 3).await;
                let ev = a.events_since(m);
                let got = state_rows(&ev, s.id);
                assert!(
                    got.is_empty(),
                    "vanilla: {nbt} is the DEFAULT state — index {IDX_STATE} must be OMITTED \
                     (ServerEntity.java:97), got {got:?}:\n{}",
                    fmt_events(&ev)
                );
            }
        }
    }
    a.assert_healthy();
}

/// VANILLA: a summoned non-idle armadillo with NO danger unrolls at the
/// FIRST entity tick. `ArmadilloAi.ARMADILLO_ROLLING_OUT` (CORE one-shot,
/// `ArmadilloAi.java`): DANGER_DETECTED_RECENTLY ABSENT && isScared →
/// `rollOut()` (`Armadillo.java:285-291`): `ARMADILLO_UNROLL_FINISH` via
/// `makeSound` (volume `getSoundVolume` 1.0 — `LivingEntity.java:2453-2455`,
/// pitch `getVoicePitch` (rand−rand)·0.2+1.0 ∈ (0.8, 1.2) OPEN —
/// `LivingEntity.java:2457-2459`) + state IDLE. The entity's first server
/// tick is the tick AFTER the summon (edge_drops_support timing note —
/// the summon runs between ticks).
/// PATH: op player; per state summon `{state:...}`; bounded wait for the
/// unroll sound + the state row 0.
/// EXPECT: EXACTLY ONE `entity.armadillo.unroll_finish` (1.0, pitch in
/// (0.8, 1.2)) within 5 ticks of the summon, and the last index-18 row
/// 0 by then — for scared, rolling AND unrolling alike.
/// WHY: the CORE activity runs every tick and the one-shot's gate
/// (no danger) holds for a freshly summoned mob.
/// DETECTS: the unroll never firing (stuck-scared mobs), the sound being
/// dropped, a wrong state after unroll.
/// LIMITS: only the no-danger path; the danger-driven chain is the S4
/// row; `ENTITY_ACTION` game events are server-side (no wire surface).
async fn sc_armadillo_scared_summon_unrolls_at_first_tick(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_UNROLL, [8.5, 64.0, 8.5]).await;
    for (i, state) in ["scared", "rolling", "unrolling"].into_iter().enumerate() {
        let pos = [10.5 + 2.0 * i as f64, 64.0, 10.5];
        let m = a.mark();
        let s = summon(b, &a, "armadillo", pos, &format!(r#"{{state:"{state}"}}"#)).await;
        let ev = await_event(
            b,
            &a,
            m,
            5,
            &format!("the unroll_finish of the summoned {state} armadillo"),
            |ev| !sound_reports(ev, "entity.armadillo.unroll_finish").is_empty(),
        )
        .await;
        assert_one_sound_volume_range(
            &ev,
            "entity.armadillo.unroll_finish",
            1.0,
            0.8,
            1.2,
            &format!("the {state} armadillo's first-tick rollOut"),
        );
        steps(b, 2).await;
        let all = a.events_since(m);
        assert_eq!(
            sound_reports(&all, "entity.armadillo.unroll_finish").len(),
            1,
            "vanilla: the {state} armadillo must unroll EXACTLY once (Armadillo.java:285-291 \
             fires only while isScared), got:\n{}",
            fmt_events(&all)
        );
        assert_eq!(
            last_state(&all, s.id),
            Some(STATE_IDLE),
            "vanilla: after rollOut the state must read IDLE 0 (Armadillo.java:289), got {:?}:\n{}",
            last_state(&all, s.id),
            fmt_events(&all)
        );
    }
    a.assert_healthy();
}

/// VANILLA: the shed scute drops at the EXACT tick `scute_time` allows.
/// `Armadillo.customServerAiStep` (`Armadillo.java:148-155`):
/// `isAlive && --scuteTime <= 0 && shouldDropLoot` (LivingEntity.java:592-594:
/// !baby && gamerule mobDrops — default true) → `dropFromGiftLootTable`
/// `ARMADILLO_SHED` (`BuiltInLootTables.java:104` =
/// `unz/data/minecraft/loot_table/gameplay/armadillo_shed.json`: gift,
/// one pool, rolls 1, `minecraft:armadillo_scute`) → one ItemEntity;
/// on success `ARMADILLO_SCUTE_DROP` 1.0/pitch (rand−rand)·0.2+1.0
/// (`Armadillo.java:150`). `scute_time` NBT (`:263,270-272`) replaces the
/// constructor random (`:81`). The entity's first tick is summon+1, so
/// `scute_time:3` sheds at summon+3 EXACTLY (decrements 3→2→1→0). The
/// reset `pickNextScuteDropTime` ∈ [6000, 11999] (`:160-162`) makes any
/// window < 6000 scute-free after the shed. A BABY (`Age` negative —
/// `AgeableMob.java:145-151,176-182`) fails `shouldDropLoot` → never sheds.
/// PATH: op player; summon adult `{scute_time:3}` ~4.5 blocks from the
/// player (no pickup); bounded exact-tick asserts; then a 100-tick negative
/// window; baby `{Age:-24000, scute_time:3}` negative row.
/// EXPECT: adult: one `armadillo_scute` ItemEntity (count 1) at EXACTLY
/// summon+3 and ONE `entity.armadillo.scute_drop` (1.0, pitch (0.8, 1.2))
/// at the same tick; NO further scute/sound through summon+103. Baby: no
/// scute ItemEntity and no scute_drop through summon+10.
/// WHY: the decrement is per server tick and the NBT value is deterministic.
/// DETECTS: off-by-one shed timing, a shed that never fires, baby shedding,
/// a reset window shorter than 6000 (double-shed bug).
/// LIMITS: the ItemEntity's spawn offset/velocity are RNG (not asserted);
/// the game event ENTITY_PLACE is server-side (no wire surface).
async fn sc_armadillo_shed_scute_exact_ticks(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_SHED, [8.5, 64.0, 8.5]).await;
    let item_ty = crate::vanilla_likeness::vanilla::entity_type("item");

    // Adult exact-tick shed.
    let pos = [12.5, 64.0, 10.5];
    let m = a.mark();
    let s = summon(b, &a, "armadillo", pos, "{scute_time:3}").await;
    let want = s.tick + 3;
    let ev = await_event(b, &a, m, 8, "the shed scute ItemEntity", |ev| {
        !added(ev, item_ty).is_empty()
    })
    .await;
    let items = added(&ev, item_ty);
    assert_eq!(
        items.len(),
        1,
        "vanilla: the shed spawns EXACTLY ONE scute ItemEntity (armadillo_shed.json rolls 1), \
         got {:?}:\n{}",
        items,
        fmt_events(&ev)
    );
    assert_eq!(
        items[0].0,
        want,
        "vanilla: scute_time:3 sheds at summon+3 EXACTLY (Armadillo.java:148 decrements once \
         per server tick; first entity tick = summon+1), got tick {} (summon {}):\n{}",
        items[0].0,
        s.tick,
        fmt_events(&ev)
    );
    assert_eq!(
        item_data(&ev, items[0].1),
        Some(("armadillo_scute".to_string(), 1)),
        "vanilla: the shed item must be ONE armadillo_scute (armadillo_shed.json), got {:?}",
        item_data(&ev, items[0].1)
    );
    let drops = sound_reports(&ev, "entity.armadillo.scute_drop");
    assert_eq!(
        drops.len(),
        1,
        "vanilla: EXACTLY ONE scute_drop with the shed (Armadillo.java:150), got {drops:?}"
    );
    assert_eq!(
        drops[0].0,
        want,
        "vanilla: the scute_drop sound stamps at the shed tick {want} (same code path), \
         got {}:\n{}",
        drops[0].0,
        fmt_events(&ev)
    );
    assert!(
        (drops[0].1 - 1.0).abs() < 1e-6 && drops[0].2 > 0.8 && drops[0].2 < 1.2,
        "vanilla: scute_drop is 1.0 volume with pitch (rand−rand)·0.2+1.0 ∈ (0.8, 1.2) OPEN \
         (Armadillo.java:150), got {}/{}",
        drops[0].1,
        drops[0].2
    );
    // The reset is ≥ 6000 ticks: nothing else through summon+103.
    steps(b, 100).await;
    let all = a.events_since(m);
    let extra = added(&all, item_ty);
    assert_eq!(
        extra.len(),
        1,
        "vanilla: the next shed is ≥ 6000 ticks out (pickNextScuteDropTime — Armadillo.java:160-162), \
         got {} item entities:\n{}",
        extra.len(),
        fmt_events(&all)
    );
    assert_eq!(
        sound_reports(&all, "entity.armadillo.scute_drop").len(),
        1,
        "vanilla: only the summon+3 shed sound may appear within +100, got:\n{}",
        fmt_events(&all)
    );

    // Baby negative: never sheds (shouldDropLoot requires !isBaby).
    let m2 = a.mark();
    let baby = summon(
        b,
        &a,
        "armadillo",
        [12.5, 64.0, 12.5],
        "{Age:-24000,scute_time:3}",
    )
    .await;
    steps(b, 10).await;
    let ev2 = a.events_since(m2);
    let baby_items = added(&ev2, item_ty);
    assert!(
        baby_items.is_empty(),
        "vanilla: a BABY armadillo fails shouldDropLoot (LivingEntity.java:592-594) — no scute \
         may spawn for scute_time:3 baby #{}:\n{}",
        baby.id,
        fmt_events(&ev2)
    );
    assert!(
        sound_reports(&ev2, "entity.armadillo.scute_drop").is_empty(),
        "vanilla: a baby must not play scute_drop:\n{}",
        fmt_events(&ev2)
    );
    a.assert_healthy();
}

/// VANILLA: the attack→roll→scared chain and the scared hurt-sound
/// contract. `actuallyHurt` (`Armadillo.java:303-316`): a LivingEntity
/// attacker sets DANGER_DETECTED_RECENTLY (expiry 80 — `:307`) and, when
/// `canStayRolledUp()` (`:348-350` — true on flat ground), calls
/// `rollUp()` (`:275-283`: ARMADILLO_ROLL via `makeSound` → 1.0/
/// (rand−rand)·0.2+1.0 + ROLLING). `ArmadilloBallUp.tick`
/// (`ArmadilloAi.java`): `shouldSwitchToScaredState` (ROLLING &&
/// inStateTicks > 10 — `Armadillo.java:107-109,412`) → SCARED +
/// ARMADILLO_LAND (`playSound` default 1.0/1.0 — `Entity.java:1611-1614`)
/// iff onGround. `inStateTicks` resets on every state change
/// (`:119-126`); `Armadillo.tick` (`:164-176`) increments it AFTER
/// `super.tick()` (which runs the brain), so the BallUp check sees k−1 at
/// entity tick k and the SCARED row lands at attack tick + 12 EXACTLY
/// (stock-verified: roll T=21 → SCARED t33 — gate3 log 2026-12-16).
/// `hurtServer` (`:294-300`): scared damage = (damage − 1)/2;
/// `getHurtSound` (`:373-375`): scared → ARMADILLO_HURT_REDUCED, else
/// ARMADILLO_HURT — entity health is NOT wire-synced, the sound name is
/// the observable (`/damage` uses `damageSources().generic()` —
/// `DamageCommand.java:28` — no attacker entity, so `actuallyHurt` does
/// not re-roll; the reduction still applies).
/// PATH: op player 1 block from the summon; ATTACK packet; exact-tick
/// state/sound asserts; `/damage <id> 5` → HURT_REDUCED; control: fresh
/// idle summon → `/damage 5` → HURT (never HURT_REDUCED).
/// EXPECT: ROLL sound (1.0, pitch (0.8, 1.2)) within +2 of the attack and
/// state 1 by then; state 2 row + EXACTLY ONE LAND (1.0/1.0) at
/// attack+12 EXACTLY (the BallUp check sees k−1 at entity tick k —
/// Armadillo.tick increments inStateTicks AFTER super.tick() runs the
/// brain — Armadillo.java:164-176; stock-verified roll T=21 → SCARED t33);
/// one HURT_REDUCED (1.0, pitch (0.8, 1.2)) and ZERO HURT within
/// +5 of the scared `/damage 5`; the control plays HURT and ZERO
/// HURT_REDUCED.
/// WHY: every quantity here is deterministic (the pitch is the only RNG
/// and is asserted as a range).
/// DETECTS: the roll never starting, the ROLLING→SCARED threshold being
/// off by a tick, the scared hurt-sound branch missing, the damage
/// halving being absent (only observable via the sound branch here).
/// LIMITS: the halved AMOUNT itself is not wire-visible (health is not
/// synced for non-players) — the sound branch is the contract; the
/// peek/EntityEvent-64 cycle needs ≥ 150 ticks of continuously refreshed
/// danger (ArmadilloAi pickNextPeekTimer ≥ 150 vs the 80-tick danger) and
/// is documented as uncovered in the area doc.
async fn sc_armadillo_attack_roll_scared_hurt(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_ATTACK, [10.5, 64.0, 10.5]).await;

    // The attack chain.
    let m = a.mark();
    let s = summon(b, &a, "armadillo", [11.5, 64.0, 10.5], "").await;
    a.send(out::attack(s.id));
    b.quiet().await;
    let ev = await_event(
        b,
        &a,
        m,
        4,
        "the roll sound of the attacked armadillo",
        |ev| !sound_reports(ev, "entity.armadillo.roll").is_empty(),
    )
    .await;
    assert_one_sound_volume_range(
        &ev,
        "entity.armadillo.roll",
        1.0,
        0.8,
        1.2,
        "the attacked armadillo's rollUp (Armadillo.java:280 via makeSound)",
    );
    // The roll sound stamps at the ATTACK-PROCESSING tick T (rollUp runs
    // inside packet handling — Armadillo.java:280); inStateTicks resets at
    // T (:119-126). The entity tick order: `Armadillo.tick` (:164-176)
    // runs `super.tick()` FIRST (which reaches customServerAiStep →
    // BallUp.tick via the brain) and increments `inStateTicks` AFTER —
    // so at entity tick k the BallUp check sees k−1, and
    // `shouldSwitchToScaredState` (k−1 > 10, :107-109) fires at k = 12:
    // the SCARED row lands at T+12 EXACTLY (stock-verified: roll T=21 →
    // SCARED t33, gate3 log 2026-12-16). Anchor on the sound tick, NOT
    // on the AddEntity tick (the tracker can pair AddEntity late).
    let t0 = sound_reports(&ev, "entity.armadillo.roll")[0].0;
    assert_eq!(
        last_state(&ev, s.id),
        Some(STATE_ROLLING),
        "vanilla: rollUp must pair state ROLLING 1 (Armadillo.java:281), got {:?}:\n{}",
        last_state(&ev, s.id),
        fmt_events(&ev)
    );
    // The exact-tick ROLLING→SCARED transition at t0 + 12 (the BallUp
    // check sees k−1 at entity tick k — see the t0 comment above). The
    // WAIT is permissive (any SCARED row) so a mismatch fails at the
    // EXACT assert below with the observed tick in the message — never a
    // bare timeout.
    let want = t0 + 12;
    let ev2 = await_event(b, &a, m, 16, "the SCARED state row at attack+12", |ev| {
        state_rows(ev, s.id).iter().any(|(_, v)| *v == STATE_SCARED)
    })
    .await;
    let scared_rows = state_rows(&ev2, s.id)
        .into_iter()
        .filter(|(_, v)| *v == STATE_SCARED)
        .collect::<Vec<_>>();
    assert!(
        !scared_rows.is_empty(),
        "vanilla: the state must reach SCARED 2 (ArmadilloAi shouldSwitchToScaredState), \
         got {:?}:\n{}",
        state_rows(&ev2, s.id),
        fmt_events(&ev2)
    );
    assert!(
        scared_rows.iter().all(|(t, _)| *t == want),
        "vanilla: the SCARED row must land at attack+{want} EXACTLY (the BallUp \
         check sees k−1 at entity tick k — Armadillo.tick increments \
         inStateTicks AFTER super.tick() runs the brain — Armadillo.java:164-176; \
         11 > 10 at k=12 — :107-109,:119-126), got {scared_rows:?}"
    );
    let lands = sound_reports(&ev2, "entity.armadillo.land");
    assert_eq!(
        lands.len(),
        1,
        "vanilla: EXACTLY ONE land sound with the SCARED switch (ArmadilloAi — onGround), \
         got {lands:?}"
    );
    assert_eq!(
        lands[0].0,
        want,
        "vanilla: the land sound stamps at attack+{want} EXACTLY (same code path as the state \
         row), got {}:\n{}",
        lands[0].0,
        fmt_events(&ev2)
    );
    assert!(
        (lands[0].1 - 1.0).abs() < 1e-6 && (lands[0].2 - 1.0).abs() < 1e-6,
        "vanilla: land is playSound(event) default 1.0/1.0 (Entity.java:1611-1614), \
         got {}/{}",
        lands[0].1,
        lands[0].2
    );

    // The scared hurt-sound branch: /damage 5 while SCARED (UUID form —
    // the bare entity-id argument is rejected: `argument.entity.notfound`,
    // gate3 log; the aquatic nautilus row pins the same UUID form).
    let m2 = a.mark();
    cmd(
        b,
        &a,
        &format!("damage {} 5", uuid_str(s.uuid)),
        "commands.damage.success",
    )
    .await;
    let ev3 = await_event(
        b,
        &a,
        m2,
        5,
        "the hurt_reduced sound of the scared armadillo",
        |ev| !sound_reports(ev, "entity.armadillo.hurt_reduced").is_empty(),
    )
    .await;
    assert_one_sound_volume_range(
        &ev3,
        "entity.armadillo.hurt_reduced",
        1.0,
        0.8,
        1.2,
        "the scared armadillo's hurt (Armadillo.java:373-375 via playHurtSound)",
    );
    assert!(
        sound_reports(&ev3, "entity.armadillo.hurt").is_empty(),
        "vanilla: a SCARED armadillo plays hurt_reduced, NOT hurt (Armadillo.java:374):\n{}",
        fmt_events(&ev3)
    );

    // Control: a fresh idle armadillo plays the plain hurt sound.
    let m3 = a.mark();
    let ctl = summon(b, &a, "armadillo", [10.5, 64.0, 12.5], "").await;
    cmd(
        b,
        &a,
        &format!("damage {} 5", uuid_str(ctl.uuid)),
        "commands.damage.success",
    )
    .await;
    let ev4 = await_event(
        b,
        &a,
        m3,
        5,
        "the hurt sound of the idle control armadillo",
        |ev| !sound_reports(ev, "entity.armadillo.hurt").is_empty(),
    )
    .await;
    assert_one_sound_volume_range(
        &ev4,
        "entity.armadillo.hurt",
        1.0,
        0.8,
        1.2,
        "the idle armadillo's hurt (Armadillo.java:374)",
    );
    assert!(
        sound_reports(&ev4, "entity.armadillo.hurt_reduced").is_empty(),
        "vanilla: an IDLE armadillo plays hurt, NOT hurt_reduced (Armadillo.java:373-375):\n{}",
        fmt_events(&ev4)
    );
    a.assert_healthy();
}

dual! {
    armadillo_state_nbt_pairing_matrix / stock_armadillo_state_nbt_pairing_matrix => sc_armadillo_state_nbt_pairing_matrix();
    armadillo_scared_summon_unrolls_at_first_tick / stock_armadillo_scared_summon_unrolls_at_first_tick => sc_armadillo_scared_summon_unrolls_at_first_tick();
    armadillo_shed_scute_exact_ticks / stock_armadillo_shed_scute_exact_ticks => sc_armadillo_shed_scute_exact_ticks();
    armadillo_attack_roll_scared_hurt / stock_armadillo_attack_roll_scared_hurt => sc_armadillo_attack_roll_scared_hurt();
}
