//! `entities::edge_raid_waves` — the wave machine itself: the
//! difficulty-dependent wave-1 composition, the ominous-banner leader, the
//! joinable-raider progress contract and the full EASY victory chain with
//! HERO OF THE VILLAGE (Awaiting validation).
//!
//! Source map (full citations in `edge_raid_support.rs`):
//! `Raid.spawnGroup` (:552-616) iterates `RaiderType.VALUES` in declaration
//! order (VINDICATOR, EVOKER, PILLAGER, WITCH, RAVAGER — :885-897) and per
//! type spawns `spawnsPerWaveBeforeBonus[w]` + `getPotentialBonusSpawns`
//! (:797-830): VINDICATOR/PILLAGER easy `nextInt(2)` ⇒ {0,1}, normal ⇒
//! {0,1}, hard `nextInt(3)` ⇒ {0,1,2}; EVOKER 0; WITCH easy ∥ w ≤ 2 ∥ w == 4
//! ⇒ 0 else {0,1}; RAVAGER (!easy && bonus) ⇒ {0,1} else 0. The final line
//! `bonusSpawns > 0 ? random.nextInt(bonusSpawns + 1) : 0` keeps every
//! disclosed range exact. Tables (:887): VIND {0,0,2,0,1,4,2,5}, EVO
//! {0,0,0,0,0,1,1,2}, PIL {0,4,3,3,4,4,4,2}, WIT {0,0,0,0,3,0,0,1}, RAV
//! {0,0,0,1,0,1,0,2} (bonus waves index `numGroups`). `numGroups` is FIXED
//! at Raid construction (:835-856: PEACEFUL 0, EASY 3, NORMAL 5, HARD 7), so
//! the difficulty must be set BEFORE the omen is absorbed.
//! Leader: the FIRST spawned raider with `canBeLeader()` (Ravager/Witch
//! false — `Ravager.java:365-367`, `Witch.java:255-257`; `PatrollingMonster`
//! true — :62-64) gets `setPatrolLeader(true)` + `Raid.setLeader` (:775-779):
//! HEAD = the ominous banner — `Items.BANNER` with the 8-pattern
//! `BANNER_PATTERNS` patch (`getBannerComponentPatch` :689-698) + drop chance
//! 2.0. The random 6% leader path (`PatrollingMonster.finalizeSpawn` :67-75)
//! is EVENT-spawn-exempt, so the leader choice is deterministic. Weapons:
//! pillager CROSSBOW mainhand (`Pillager.populateDefaultEquipmentSlots`
//! :157-159, unconditional); vindicator IRON_AXE mainhand via
//! `applyRaidBuffs` (`Vindicator.java:167-179` — its
//! `populateDefaultEquipmentSlots` :135-140 SKIPS the axe when a raid is
//! already set, and `joinRaid` sets the raid before `finalizeSpawn`).
//! Equipment reaches the client in the tracking-start pairing bundle
//! (`ServerEntity.sendPairingData` :331-371: AddEntity + entity data +
//! attributes + ONE `ClientboundSetEquipmentPacket` with every non-empty
//! slot, ids MAINHAND 0 … HEAD 5 — `EquipmentSlot.java`), i.e. stamped with
//! the spawn tick.
//! Join: `Raider.aiStep` (:89-117) — a `canJoinRaid` raider without a raid
//! joins at `gameTime % 20 == 0` via `level.getRaidAt(blockPosition)` +
//! `Raids.canJoinRaid` (alive ∧ canJoinRaid ∧ noActionTime ≤ 2400 —
//! `Raids.java:112-114`) → `joinRaid(level, groupsSpawned, raider, null,
//! exists=true)` → `addWaveMob(updateHealth=true)` (`Raid.java:743-773`:
//! `totalHealth += getHealth()`, then `updateBossbar`). Summoned raiders get
//! `canJoinRaid = true` (`Raider.finalizeSpawn` :294-297 — non-witch). The
//! boss bar is the join observable: progress = livingHealth/totalHealth, and
//! `Raider.hurtServer` (:285-291) refreshes it BEFORE the damage lands, so a
//! damage burst leaves the bar one hit stale — the join's update is the
//! first packet that reflects the new denominator.
//! Victory: `Raid.tick` (:399-425) — `isStarted && !hasMoreWaves &&
//! raidersAlive == 0`: `postRaidTicks` increments while < 40, then
//! VICTORY + every hero (a PLAYER-killer death credit, `Raider.die`
//! :125-146) gets `HERO_OF_THE_VILLAGE` 48000 ticks amplifier
//! `raidOmenLevel - 1` (ambient false, visible false, showIcon true →
//! own-player ADD flags 12 with the blend bit). `hasBonusWave` (:473-475):
//! `raidOmenLevel > 1` — an amp-2 omen levels the raid to 3
//! (`absorbRaidOmen` :263-278: level += amp+1, clamp [0,5]) → EASY runs 3 +
//! 1 bonus waves. The celebration branch (:428-444): victory.full name at
//! celebration tick 20 (= VICTORY+20), REMOVE at tick 600 (= VICTORY+600,
//! checked before the % 20 name block).
//!
//! Cadence law (re-derived from `Raid.tick` — the countdown branch does not
//! return, so a wave spawns ON the tick its cooldown hits 0): wave 1 lands
//! at ADD_tick+299; after a reset at R (first raid tick with zero raiders
//! alive and `groupsSpawned > 0`) the next wave lands at R+300 =
//! (last-death tick)+301.
//!
//! SmolMC: every scenario fails at the village fixture's villager summon
//! (`commands.summon.failed` — no villager/illager `MobKind`), a uniform
//! SETUP mask; the stock witnesses carry the contract.

use super::edge_drops_support::cmd;
// The `/`-form `dual!` (SmolMC test + ignored stock witness per scenario)
// from `edge_phys_support`; the explicit import shadows the differently
// shaped `dual!` re-exported by the `edge_spawn_support` glob below.
use super::edge_phys_support::dual;
use super::edge_raid_support::*;
use super::edge_spawn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, Component};
use crate::vanilla_likeness::harness::{Client, fmt_events};
use crate::vanilla_likeness::vanilla;

/// village → Bad Omen (amp `amp`) → 1-second (20-tick) Raid Omen → raid →
/// bulk-step to wave 1. Returns `(client, mark, add_tick, wave1 raiders)`
/// with wave 1 asserted to have spawned at ADD_tick+299.
async fn village_raid_wave1(
    b: &Backend,
    name: &str,
    amp: i32,
) -> (Client, usize, u64, Vec<RaiderAdd>) {
    let c = village(b, name, Env::NIGHT_CREATIVE).await;
    let (mark, _conv) = start_raid_via_omen(b, &c, amp).await;
    let (a_tick, _a) = single_add(&c.events_since(mark));
    // Bulk to wave 1: ticks a_tick+1 .. a_tick+299; the wave's AddEntities
    // (and horn) are stamped with the LAST bulk tick, a_tick+299.
    b.tick_bulk(299).await;
    b.quiet().await;
    let w1 = raiders_at(&c.events_since(mark), a_tick + 299);
    assert!(
        !w1.is_empty(),
        "PRECONDITION: wave 1 spawned at ADD_tick+299:\n{}",
        fmt_events(&c.events_since(mark))
    );
    (c, mark, a_tick, w1)
}

/// Kills every raider in `raiders` through the stock console in one burst
/// (no steps between commands: all `die()` calls and their boss-bar progress
/// packets land at the same frozen tick). Returns the frozen tick of the
/// burst — the tick of the final `UPDATE_PROGRESS(0.0)` packet.
async fn kill_burst(b: &Backend, c: &Client, raiders: &[RaiderAdd]) -> u64 {
    let mark = c.mark();
    for r in raiders {
        kill_uuid(b, c, r.uuid).await;
    }
    let s = stock_only(b, "kill burst");
    let f = s.game_time().await;
    // The final death's `removeFromRaid` → `updateBossbar` sends progress
    // 0.0 at the burst tick — the cadence anchor. (It must already be in
    // the buffer: the commands ran between ticks.)
    s.quiet().await;
    let hits = boss_hits(&c.events_since(mark));
    let zero: Vec<&BossHit> = hits
        .iter()
        .filter(|h| h.op == 2 && h.progress == Some(0.0))
        .collect();
    assert_eq!(
        zero.len(),
        1,
        "PRECONDITION: the kill burst ends with exactly one \
         UPDATE_PROGRESS(0.0) at the burst tick (frozen {f}):\n{}",
        fmt_events(&c.events_since(mark))
    );
    assert_eq!(
        zero[0].tick, f,
        "the final progress packet is stamped with the burst's frozen tick"
    );
    f
}

/// VANILLA: on HARD the wave-1 composition widens exactly by the hard bonus
/// roll: VINDICATOR 0 + `nextInt(3)` ∈ [0,2], PILLAGER 4 + `nextInt(3)` ∈
/// [4,6]; evoker/witch/ravager stay 0 on wave 1 at every difficulty (table
/// zeros; witch `wav ≤ 2` → 0; ravager needs a bonus wave). The difficulty
/// must be set BEFORE the omen is absorbed because `numGroups` (7 on hard)
/// is fixed at Raid construction.
/// PATH: village → `difficulty hard` → Bad Omen amp 0 → raid → wave 1.
/// EXPECT: wave 1 at ADD_tick+299 with vindicator count ∈ [0,2], pillager
/// count ∈ [4,6], total ∈ [4,8], zero evoker/witch/ravager AddEntities.
/// WHY: `getPotentialBonusSpawns` case 0/2 hard branch (:803-813, :829) and
/// the wave-1 table row (:887).
/// DETECTS: a bonus roll that ignores difficulty (easy/normal ranges), a
/// numGroups that is read lazily (the raid would still be EASY), evokers or
/// witches leaking into wave 1.
/// LIMITS: the two random draws inside their disclosed ranges are not
/// pinned; this is a ~300-tick witness (bulk-stepped, single-thread class).
async fn sc_hard_wave_1_widens_the_bonus_roll(b: &Backend) {
    let c = village(b, "Waves1", Env::NIGHT_CREATIVE).await;
    set_difficulty(b, &c, "Waves1", "hard", 3).await;
    let (mark, _conv) = start_raid_via_omen(b, &c, 0).await;
    let (a_tick, _a) = single_add(&c.events_since(mark));
    b.tick_bulk(299).await;
    b.quiet().await;
    let ev = c.events_since(mark);
    let w1 = raiders_at(&ev, a_tick + 299);
    assert!(
        !w1.is_empty(),
        "PRECONDITION: wave 1 spawned at ADD_tick+299:\n{}",
        fmt_events(&ev)
    );
    let vind = w1.iter().filter(|r| r.kind == "vindicator").count();
    let pil = w1.iter().filter(|r| r.kind == "pillager").count();
    let mut failures: Vec<String> = Vec::new();
    if !(0..=2).contains(&vind) {
        failures.push(format!(
            "vindicator count {vind} outside [0, 2] (0 + nextInt(3))"
        ));
    }
    if !(4..=6).contains(&pil) {
        failures.push(format!(
            "pillager count {pil} outside [4, 6] (4 + nextInt(3))"
        ));
    }
    if !(4..=8).contains(&w1.len()) {
        failures.push(format!("wave-1 total {} outside [4, 8]", w1.len()));
    }
    let leaked = raider_adds(&ev, &["evoker", "witch", "ravager"]);
    if !leaked.is_empty() {
        failures.push(format!(
            "{} evoker/witch/ravager AddEntities (wave-1 counts are 0 at \
             every difficulty)",
            leaked.len()
        ));
    }
    assert!(
        failures.is_empty(),
        "HARD wave-1 composition rows:\n{}\n{}",
        failures.join("\n"),
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: every wave has exactly ONE leader — the first `canBeLeader()`
/// raider in spawn order (`RaiderType.VALUES` order VINDICATOR, EVOKER,
/// PILLAGER, WITCH, RAVAGER — `Raid.java:887`; the random 6% patrol-leader
/// roll is EVENT-spawn-exempt — `PatrollingMonster.finalizeSpawn` :69-71
/// excludes EVENT). The leader wears the ominous banner — the `white_banner`
/// ITEM (`Raid.getOminousBannerTemplate` :702-704 builds on
/// `Items.BANNER.white()`; the ominous identity is the component PATCH, not
/// the item id) in HEAD slot 5, carrying all four components of
/// `getBannerComponentPatch` :689-700: `banner_patterns` (the 8
/// (pattern, dye) pairs of :691 in order), `tooltip_display`
/// (`DEFAULT.withHidden(BANNER_PATTERNS, true)` — :694), `item_name`
/// (translatable `block.minecraft.ominous_banner` — :695 + :105) and
/// `rarity` (UNCOMMON = 1 — :697 + `Rarity.java:14`). Non-leaders wear no
/// head item. Weapons: vindicator IRON_AXE mainhand (slot 0, via
/// `applyRaidBuffs`), pillager CROSSBOW mainhand (slot 0, via
/// `finalizeSpawn`). Equipment rides the tracking-start pairing bundle,
/// stamped with the spawn tick.
/// PATH: village → raid EASY amp 0 → wave 1 → equipment packets in
/// [ADD_tick+299, ADD_tick+301].
/// EXPECT: exactly one slot-5 `white_banner` carrying all four patch
/// component IDs (presence asserted — the value-level ground truth is
/// wire-verified and recorded in the area doc; see the inline note), on a
/// vindicator iff a vindicator spawned (else the first pillager — NORMAL
/// wave 1 = 4 pillagers: `Raid.java:887` index 0 gives PILLAGER 4 and
/// every other type 0); every raider's slot 0 matches its kind's weapon;
/// no other raider has a slot 5.
/// WHY: `spawnGroup`'s `leaderSet` flag (:574-578), `setLeader` (:775-779),
/// `getBannerComponentPatch` (:689-700), `getOminousBannerTemplate`
/// (:702-704), the `RaiderType.VALUES` order (:887), the two weapon sources
/// above.
/// DETECTS: zero or multiple banners, a banner on the wrong raider (spawn
/// order/leadership), a wrong weapon per kind, a banner without any of the
/// four patch components, equipment that never syncs.
/// LIMITS: the banner patch VALUE contents are asserted by component ID
/// presence only — value-level matching needs the proposed harness codecs
/// (area doc: Harness issues; the unpatched shared harness lacks the
/// `tooltip_display`/`rarity` variants, and this test must compile against
/// both). The full wire-verified values (8 (pattern, dye) pairs in :691
/// order — cyan 9 / light_gray 8 / gray 7 / black 15; `tooltip_display`
/// {hide false, hidden [banner_patterns]}; item_name translate key; rarity
/// 1) are recorded in the area doc and the mutation-copy evidence
/// (`raid_mut_leader.log`, tick 375). The drop chance 2.0 (:778) is not
/// wire-observable; the equipment window is [spawn, spawn+2] because a late
/// re-pairing would still be caught.
async fn sc_wave_leader_carries_the_ominous_banner(b: &Backend) {
    let (c, mark, a_tick, w1) = village_raid_wave1(b, "Waves2", 0).await;
    let window_end = a_tick + 301;
    // Per-raider merged equipment slot map from the pairing window.
    let mut slots_of: std::collections::HashMap<
        i32,
        std::collections::HashMap<u8, (String, Vec<(i32, Component)>)>,
    > = std::collections::HashMap::new();
    let ev = c.events_since(mark);
    for e in ev.iter().filter(|e| e.tick <= window_end) {
        if let Cb::Equipment { id, slots } = &e.pkt {
            let entry = slots_of.entry(*id).or_default();
            for (slot, stack) in slots {
                entry.insert(*slot, (stack.name().to_string(), stack.components.clone()));
            }
        }
    }
    let vind = w1.iter().filter(|r| r.kind == "vindicator").count();
    let want_leader = if vind > 0 { "vindicator" } else { "pillager" };
    let mut failures: Vec<String> = Vec::new();
    let mut banner_count = 0;
    let mut banner_kind: Option<&str> = None;
    for r in &w1 {
        let Some(slots) = slots_of.get(&r.id) else {
            failures.push(format!(
                "{} ({}) got no equipment packet in the pairing window",
                r.kind, r.id
            ));
            continue;
        };
        // Weapon: slot 0 by kind.
        let want_weapon = match r.kind.as_str() {
            "vindicator" => "iron_axe",
            "pillager" => "crossbow",
            other => {
                failures.push(format!("unexpected wave-1 kind {other}"));
                continue;
            }
        };
        match slots.get(&0) {
            Some((name, _)) if name == want_weapon => {}
            other => failures.push(format!(
                "{} ({}) mainhand {:?} != {want_weapon}",
                r.kind,
                r.id,
                other.map(|(n, _)| n)
            )),
        }
        // Banner: exactly one slot 5 across the whole wave. The ominous
        // identity is the component PATCH on the white_banner item
        // (`Raid.getOminousBannerTemplate` :702-704 — `Items.BANNER.white()`
        // base); all four patch components of `getBannerComponentPatch`
        // :689-700 must ride the wire. Value-level matching would need the
        // proposed harness codecs (area doc: Harness issues) — the
        // wire-verified values are recorded in the area doc + the
        // mutation-copy evidence (`raid_mut_leader.log` tick 375): the 8
        // (pattern, dye) pairs of :691 in order, tooltip_display {hide
        // false, hidden [banner_patterns]}, item_name translate
        // "block.minecraft.ominous_banner", rarity 1 = UNCOMMON.
        match slots.get(&5) {
            Some((name, comps)) if name == "white_banner" => {
                banner_count += 1;
                banner_kind = Some(&r.kind);
                for want in [
                    vanilla::component_id("banner_patterns"),
                    vanilla::component_id("tooltip_display"),
                    vanilla::component_id("item_name"),
                    vanilla::component_id("rarity"),
                ] {
                    if !comps.iter().any(|(id, _)| *id == want) {
                        failures.push(format!(
                            "{} ({}) banner lacks the {want} component of \
                             the ominous patch",
                            r.kind, r.id
                        ));
                    }
                }
            }
            Some((name, _)) => failures.push(format!(
                "{} ({}) HEAD slot holds {name}, expected the white_banner \
                 carrying the ominous banner patch",
                r.kind, r.id
            )),
            None => {}
        }
    }
    if banner_count != 1 {
        failures.push(format!(
            "expected exactly one banner leader, found {banner_count}"
        ));
    }
    if banner_kind != Some(want_leader) {
        failures.push(format!(
            "banner leader {:?} != {want_leader} (leader = first canBeLeader() \
             in spawn order — RaiderType.VALUES: VINDICATOR, EVOKER, PILLAGER, \
             WITCH, RAVAGER, Raid.java:887; NORMAL wave 1 = 4 pillagers)",
            banner_kind
        ));
    }
    assert!(
        failures.is_empty(),
        "wave-1 leadership/equipment rows:\n{}\n{}",
        failures.join("\n"),
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: the join contract. A summoned pillager (canJoinRaid, `Raider.
/// finalizeSpawn` :294-297) inside the raid's 96-block radius joins at the
/// first `gameTime % 20 == 0` entity tick: `joinRaid(groupsSpawned, …,
/// exists=true)` → `addWaveMob(updateHealth=true)` → `totalHealth += 24` →
/// `updateBossbar`. Because `Raider.hurtServer` refreshes the bar BEFORE the
/// damage lands (:285-291), an initial damage burst (1.0 per wave-1 raider,
/// one chat `/damage` each) leaves N−1 progress packets whose LAST value is
/// one hit stale — (24N−(N−1))/(24N) — and the bar then stays silent until
/// the join adds the summoner's full 24 health: exactly one UPDATE_PROGRESS
/// to (23N+24)/(24N+24), f32 bit-exact (all operands are small integers;
/// one IEEE division).
/// PATH: village → raid EASY amp 0 → wave 1 (N raiders) → damage burst →
/// summon a pillager at (10.5, 64, 10.5) (console, ~14 blocks from the
/// player, within the raid radius of the bed center) → bounded join wait.
/// EXPECT: the summoner's AddEntity (a NEW id, not a wave-1 raider); N−1
/// damage-burst progress packets at one frozen tick with the disclosed
/// values; zero progress packets between the burst and the join; exactly one
/// UPDATE_PROGRESS to (23N+24)/(24N+24) within 25 ticks of the summon.
/// WHY: the join arithmetic above; `Raids.canJoinRaid` (alive ∧ canJoinRaid
/// ∧ noActionTime ≤ 2400 — a fresh summoner passes); the raid center (bed
/// POI mean) is within 9216 of the summon block.
/// DETECTS: a summoner that never joins, a join that skips the health
/// denominator, a progress value computed from max health instead of current
/// health, spurious bar traffic in the silent window.
/// LIMITS: the join tick is bounded (≤25 ticks — the % 20 phase plus the
/// summon's own tick), not pinned; the summoner's wandering before the join
/// is irrelevant (it stays within the radius); the damage burst uses 1.0
/// damage so every raider survives at 23.0 (no death/removal traffic). The
/// join COUNT is scoped to the post-summon window (j_mark) because the
/// countdown stream carries an f32-identical collision value at N=4 —
/// 290/300 = 29/30 = (23*4+24)/(24*4+24) = 116/120 — a wide-window scan
/// would count it twice (observed, revision 11).
async fn sc_summoned_raider_joins_the_active_raid_progress(b: &Backend) {
    let (c, mark, _a_tick, w1) = village_raid_wave1(b, "Waves3", 0).await;
    let n = w1.len() as i32;
    assert!(
        (4..=6).contains(&n),
        "PRECONDITION: EASY wave 1 has 4-6 raiders, got {n}"
    );
    let t = 24.0 * n as f32; // wave-1 totalHealth (fresh raiders, 24.0 each)
    // Damage burst: one chat /damage per wave-1 raider (all between ticks).
    let d_mark = c.mark();
    for r in &w1 {
        cmd(
            b,
            &c,
            &format!("damage {} 1.0", uuid_string(r.uuid)),
            "commands.damage.success",
        )
        .await;
    }
    let s = stock_only(b, "join damage burst");
    let f_d = s.game_time().await;
    s.quiet().await;
    let ev = c.events_since(d_mark);
    let hits_d = boss_hits(&ev);
    let progs: Vec<&BossHit> = hits_d.iter().filter(|h| h.op == 2).collect();
    // The i-th damage's hurtServer refresh reads the PRE-damage health:
    // i = 1 is silent (1.0 == 1.0), i = 2..=N send (24N−i+1)/(24N).
    let want: Vec<f32> = (2..=n).map(|i| (t - (i - 1) as f32) / t).collect();
    let got: Vec<Option<f32>> = progs.iter().map(|h| h.progress).collect();
    assert_eq!(
        got.len(),
        want.len(),
        "damage burst sent {} progress packets, expected {} (one per \
         damage after the first):\n{}",
        got.len(),
        want.len(),
        fmt_events(&ev)
    );
    for (i, (g, w)) in got.iter().zip(want.iter()).enumerate() {
        assert_eq!(
            *g,
            Some(*w),
            "damage-burst progress row i={} (the {}-th packet): expected \
             (24N−{})/(24N) = {w:?} (hurtServer refreshes BEFORE the damage \
             lands — Raider.java:285-291)",
            i + 2,
            i + 2,
            i + 1
        );
    }
    for h in &progs {
        assert_eq!(
            h.tick, f_d,
            "every damage-burst progress packet is stamped with the burst's \
             frozen tick {f_d} (commands run between ticks)"
        );
    }
    // Summon the joiner (console summon — no NoAI; it stays near the spot).
    let sum_mark = c.mark();
    s.summon("minecraft:pillager", [10.5, 64.0, 10.5], None)
        .await;
    step_until(
        b,
        &c,
        sum_mark,
        10,
        "PRECONDITION: the summoned pillager's AddEntity",
        |ev| {
            ev.iter().any(|e| {
                matches!(e.pkt, Cb::AddEntity { id, kind, .. }
                    if kind == vanilla::entity_type("pillager")
                        && !w1.iter().any(|r| r.id == id))
            })
        },
    )
    .await;
    // The join: exactly one UPDATE_PROGRESS to (23N+24)/(24N+24), and the
    // bar silent between the burst and the join.
    let j_mark = c.mark();
    let want_join = (23.0 * n as f32 + 24.0) / (t + 24.0);
    step_until(
        b,
        &c,
        j_mark,
        25,
        "the joiner's UPDATE_PROGRESS ((23N+24)/(24N+24))",
        |ev| {
            boss_hits(ev)
                .iter()
                .any(|h| h.op == 2 && h.progress == Some(want_join))
        },
    )
    .await;
    // The join COUNT scans the POST-SUMMON window (j_mark): the countdown
    // stream can carry an f32-identical value — at N=4 the countdown passes
    // through 290/300 = 29/30, the same rational (hence the same f32) as
    // the join's (23*4+24)/(24*4+24) = 116/120 — so a wide-window scan
    // counts it twice. The join predicate's own window is the
    // summon-anchored truth (and the one step_until proved against).
    let ev_j = c.events_since(j_mark);
    let hits_j = boss_hits(&ev_j);
    let joins: Vec<&BossHit> = hits_j
        .iter()
        .filter(|h| h.op == 2 && h.progress == Some(want_join))
        .collect();
    assert_eq!(
        joins.len(),
        1,
        "exactly one join UPDATE_PROGRESS to (23N+24)/(24N+24) = {want_join:?} \
         within the post-summon window:\n{}",
        fmt_events(&ev_j)
    );
    let join_tick = joins[0].tick;
    // The silence check keeps the WIDE window (the burst→join interval spans
    // marks); the countdown collision packet is stamped with the bulk-step
    // tick (<= f_d) and the tick filter excludes it.
    let ev = c.events_since(mark);
    let silent: Vec<String> = boss_hits(&ev)
        .iter()
        .filter(|h| h.op == 2 && h.tick > f_d && h.tick < join_tick)
        .map(|h| format!("op 2 at tick {}", h.tick))
        .collect();
    assert!(
        silent.is_empty(),
        "boss-bar progress packets between the damage burst ({f_d}) and the \
         join ({join_tick}): {} — the bar must stay at its stale value until \
         the join changes the denominator",
        silent.join(", ")
    );
    c.assert_healthy();
}

/// VANILLA: the full EASY victory chain with an amp-2 omen (raid omen level
/// 3 → `hasBonusWave` → 3 + 1 = 4 waves). The player hero-kills one wave-1
/// pillager (`/damage <uuid> 100 minecraft:generic by SpawnOp` — the
/// established `by <player-name>` form; `DamageCommand` :33-34 builds the
/// DamageSource with the PLAYER as its direct entity, and `Raider.die`
/// :137-139 credits it), then every wave is cleared by
/// a console kill burst. Cadence: wave n+1 at (last wave-n death)+301.
/// After the bonus wave clears: `postRaidTicks` counts 40 ticks, VICTORY at
/// F4+41 grants HERO OF THE VILLAGE (amp = level−1 = 2, duration 48000,
/// flags 12), the celebration names the bar `victory.full` at F4+61 and
/// REMOVEs it at F4+641.
/// PATH: village → amp-2 omen → wave 1 → hero kill + burst → bulk(301) →
/// wave 2 → burst → bulk(301) → wave 3 → burst → bulk(301) → wave 4
/// (bonus) → burst → bulk(41) → VICTORY → bulk(20) → name → bulk(580) →
/// REMOVE.
/// EXPECT: wave compositions per the disclosed tables (EASY wave 2:
/// vindicator 2+{0,1}, pillager 3+{0,1}; waves 3/4: vindicator 0+{0,1},
/// pillager 3+{0,1}; no evoker/witch/ravager anywhere); each wave's
/// AddEntities exactly at the predicted tick; exactly one HOTV update at
/// F4+41 with (amp 2, 48000, flags 12); victory.full at F4+61; REMOVE at
/// F4+641.
/// WHY: `Raid.tick` victory/celebration blocks (:399-444),
/// `hasBonusWave` (:473-475), `absorbRaidOmen` (:263-278), the spawn tables
/// (:887) + bonus rolls (:797-830), `Raider.die` hero credit.
/// DETECTS: a missing bonus wave, a wrong wave cadence, a wrong composition
/// row, a HOTV grant without the hero credit (or with a wrong amplifier/
/// duration/flags), a victory name/REMOVE off the celebration cadence.
/// LIMITS: the hero kill uses the DamageCommand's `by` form instead of
/// melee (the raid contract is the PLAYER-killer credit, not the melee
/// mechanics — combat-slice territory); single RNG draws (bonus rolls,
/// spawn positions, the horn seed) stay inside their disclosed ranges; this
/// is the LONGEST witness (~1850 bulk ticks) and runs on a single test
/// thread.
async fn sc_victory_after_bonus_wave_grants_hero_of_the_village(b: &Backend) {
    let (c, mark, _a_tick, w1) = village_raid_wave1(b, "Waves4", 2).await;
    let n1 = w1.len();
    assert!(
        (4..=6).contains(&n1),
        "PRECONDITION: EASY wave 1 has 4-6 raiders, got {n1}"
    );
    // EASY wave compositions (table row + easy bonus roll ∈ {0,1}).
    // wave 2: VIND 2+{0,1} = [2,3]; wave 3: VIND 0+{0,1} = [0,1];
    // wave 4 (bonus, index numGroups=3): VIND 0+{0,1} = [0,1]; PIL always
    // 3+{0,1} = [3,4] on waves 2-4.
    let comp = |ws: &[RaiderAdd]| -> (usize, usize) {
        (
            ws.iter().filter(|r| r.kind == "vindicator").count(),
            ws.iter().filter(|r| r.kind == "pillager").count(),
        )
    };
    let (v1, p1) = comp(&w1);
    assert!(
        v1 <= 1 && (4..=5).contains(&p1),
        "wave 1 composition ({v1} vind, {p1} pil) outside [0,1]+[4,5]"
    );
    // Hero kill: one wave-1 pillager by PLAYER-source damage.
    let victim = w1
        .iter()
        .find(|r| r.kind == "pillager")
        .expect("wave 1 always has pillagers");
    cmd(
        b,
        &c,
        &format!(
            "damage {} 100 minecraft:generic by {}",
            uuid_string(victim.uuid),
            OP
        ),
        "commands.damage.success",
    )
    .await;
    // Burst-kill the rest of wave 1 (all between ticks).
    let rest: Vec<RaiderAdd> = w1.iter().filter(|r| r.id != victim.id).cloned().collect();
    let f1 = kill_burst(b, &c, &rest).await;
    // Waves 2-4: bulk(301) to the next wave tick, assert composition, burst.
    let mut last_f = f1;
    let mut wave_sizes: Vec<(usize, usize)> = Vec::new();
    for wave in 2..=4 {
        let predicted = last_f + 301;
        b.tick_bulk(301).await;
        b.quiet().await;
        let ev = c.events_since(mark);
        let ws = raiders_at(&ev, predicted);
        assert!(
            !ws.is_empty(),
            "PRECONDITION: wave {wave} spawned at F{}+301 = {predicted} \
             (cadence law: reset at F+1, countdown F+2..F+301, spawn on the \
             tick the cooldown hits 0):\n{}",
            last_f,
            fmt_events(&ev)
        );
        wave_sizes.push(comp(&ws));
        let f = kill_burst(b, &c, &ws).await;
        last_f = f;
    }
    let (v2, p2) = wave_sizes[0];
    let (v3, p3) = wave_sizes[1];
    let (v4, p4) = wave_sizes[2];
    let mut failures: Vec<String> = Vec::new();
    if !(2..=3).contains(&v2) || !(3..=4).contains(&p2) {
        failures.push(format!("wave 2 ({v2} vind, {p2} pil) outside [2,3]+[3,4]"));
    }
    if !(0..=1).contains(&v3) || !(3..=4).contains(&p3) {
        failures.push(format!("wave 3 ({v3} vind, {p3} pil) outside [0,1]+[3,4]"));
    }
    if !(0..=1).contains(&v4) || !(3..=4).contains(&p4) {
        failures.push(format!(
            "wave 4 (bonus — amp-2 omen levels the raid to 3) ({v4} vind, \
             {p4} pil) outside [0,1]+[3,4]"
        ));
    }
    assert!(
        failures.is_empty(),
        "EASY wave-composition rows:\n{}\n{}",
        failures.join("\n"),
        fmt_events(&c.events_since(mark))
    );
    // VICTORY at F4+41: HOTV (amp = level−1 = 2, 48000, flags 12).
    let f4 = last_f;
    let hotv = vanilla::mob_effect("hero_of_the_village");
    let me = c.entity();
    b.tick_bulk(41).await;
    b.quiet().await;
    let ev = c.events_since(mark);
    let effects = effect_updates(&ev, me, hotv);
    assert_eq!(
        effects.len(),
        1,
        "PRECONDITION: exactly one HERO_OF_THE_VILLAGE update at the \
         victory (F4+41 = {}):\n{}",
        f4 + 41,
        fmt_events(&ev)
    );
    assert_eq!(
        (effects[0].0, effects[0].1, effects[0].2, effects[0].3),
        (f4 + 41, 2, 48_000, 12),
        "HOTV row: (tick F4+41, amplifier raidOmenLevel−1 = 2, duration \
         48000, flags showIcon|blend = 12) — Raid.tick victory block"
    );
    // victory.full at F4+61 (celebration tick 20).
    b.tick_bulk(20).await;
    b.quiet().await;
    let ev = c.events_since(mark);
    let hits_v = boss_hits(&ev);
    let vnames: Vec<&BossHit> = hits_v
        .iter()
        .filter(|h| h.op == 3 && h.name_key.as_deref() == Some("event.minecraft.raid.victory.full"))
        .collect();
    assert_eq!(
        vnames.len(),
        1,
        "PRECONDITION: exactly one victory.full UPDATE_NAME:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        vnames[0].tick,
        f4 + 61,
        "victory.full at VICTORY+20 (celebration tick 20, % 20 name block)"
    );
    // REMOVE at F4+641 (celebration tick 600).
    b.tick_bulk(580).await;
    b.quiet().await;
    let ev = c.events_since(mark);
    let hits_r = boss_hits(&ev);
    let removes: Vec<&BossHit> = hits_r.iter().filter(|h| h.op == 1).collect();
    assert_eq!(
        removes.len(),
        1,
        "PRECONDITION: exactly one boss-bar REMOVE (celebration tick 600):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        removes[0].tick,
        f4 + 641,
        "REMOVE at VICTORY+600 (celebrationTicks >= 600, checked before the \
         % 20 name block)"
    );
    c.assert_healthy();
}

dual! {
    hard_wave_1_widens_the_bonus_roll / stock_hard_wave_1_widens_the_bonus_roll => sc_hard_wave_1_widens_the_bonus_roll();
    wave_leader_carries_the_ominous_banner / stock_wave_leader_carries_the_ominous_banner => sc_wave_leader_carries_the_ominous_banner();
    summoned_raider_joins_the_active_raid_progress / stock_summoned_raider_joins_the_active_raid_progress => sc_summoned_raider_joins_the_active_raid_progress();
    victory_after_bonus_wave_grants_hero_of_the_village / stock_victory_after_bonus_wave_grants_hero_of_the_village => sc_victory_after_bonus_wave_grants_hero_of_the_village();
}
