//! `entities::edge_ai_goals2_break` — `BreakDoorGoal` positive cases: the
//! exact 240-tick break sequence of a HARD zombie against a closed oak door,
//! and the "an OPEN door is never broken, opened or closed; the zombie
//! walks through it" interaction row. End to end (Awaiting validation).
//!
//! Scenarios run once on SmolMC and once as an ignored stock witness through
//! `edge_spawn_support::dual!`. All expectations come from `unz/net/minecraft/`
//! (cited per test; derived constants in `edge_ai_goals2_support`). The
//! trigger mechanism (open-door acquisition -> close -> re-path through the
//! closed door -> pressed -> break) and the scene geometry are derived in
//! the support module doc. Gate rows live in `edge_ai_goals2_gates.rs`.
//! Melee DAMAGE is owned by `combat` (`edge_mobs_zombie`) and door PLAYER
//! interaction by `blocks` (`doors_farming.rs`); neither is re-asserted
//! here beyond the no-damage sanity anchors below.
use super::edge_ai_goals2_support::*;
use super::edge_spawn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::vanilla;

/// VANILLA: `world/entity/ai/goal/BreakDoorGoal.java` whole class, wired by
///   `world/entity/monster/zombie/Zombie.java:91-93` (predicate
///   `dx == Difficulty.HARD`), `:102` (2-arg constructor ->
///   `doorBreakTime = -1` -> `getDoorBreakTime()` = max(240,-1) = 240),
///   `:155-170` (`setCanBreakDoors(true)` registers the goal at priority 1
///   + `navigation.setCanOpenDoors(true)`), `:378-383` (`CanBreakDoors`
///   NBT -> `readAdditionalSaveData`; `SummonCommand.java:46,66-71` passes
///   finalize=false so the random spawn rolls `Zombie.java:458,509-516`
///   never run).
///   `tick()` (`:55-78`), in order: the 1/20 roll (`:57-63`) emits
///   `levelEvent(1019, doorPos, 0)` (`LevelEvent.java:21`) + swing when not
///   swinging; `++breakTime`; `progress = (int)((float)breakTime/(float)240
///   *10.0F)`; `destroyBlockProgress(id, doorPos, progress)` on change
///   (initial lastBreakProgress -1, `:18`; recipients
///   `ServerLevel.java:1097-1111`); at `breakTime == 240` (`:73-77`):
///   `removeBlock(doorPos,false)` + `levelEvent(1021, doorPos, 0)`
///   (`LevelEvent.java:23`) + `levelEvent(2001, doorPos, getId(state AFTER
///   removal) = air 0)`. `canContinueToUse` (`:45-48`):
///   `breakTime <= 240 && !isOpen && doorPos.closerToCenterThan(mob, 2.0)
///   && HARD`; `stop()` (`:50-53`) sends progress -1. `doorPos` = UPPER
///   half (`DoorInteractGoal.java:63-70`: `(node.x, node.y+1, node.z)`).
///   Removal cascade (synchronous, `Level.java:243-248` +
///   `NeighborUpdater.java:41-62` + `DoorBlock.java:70-74` +
///   `Block.java:232-243` + `Level.java:268-286`): upper->air marks a shape
///   update; the lower half's `updateShape` returns AIR ->
///   `destroyBlock(lower, dropResources=(2&32)==0 -> true, null, 511)`:
///   `spawnDestroyParticles` -> `levelEvent(null, 2001, lower,
///   getId(oak_lower_closed))` (`Block.java:496-502`); loot table
///   `data/minecraft/loot_table/blocks/oak_door.json` (`match_block
///   half=lower` -> exactly 1 oak_door) -> `popResource` (`Block.java:389-398`);
///   lower->air; async `gameEvent(BLOCK_DESTROY)`. Direct-packet order at
///   R: destruction(10) < 2001@lower < AddEntity(item) < 1021 < 2001@upper.
///   Block-state flush: stock batches the two same-section changes into one
///   `SectionBlocksUpdate` at the NEXT tick's chunk phase
///   (`ChunkHolder.java:204-235`; `ServerChunkCache.java:344-373`;
///   `ServerLevel.tick` chunk phase precedes the entity phase) — asserted
///   in a [R, R+2] window + mirrored-state poll, both shapes accepted.
/// PATH: scene with the door OPEN -> HARD-gate zombie summon
///   `{CanBreakDoors:true}` -> LOS through the open doorway acquires the
///   player (`NearestAttackableTargetGoal.java:38-45`, 1/5/full-pass;
///   range 35 `Zombie.java:136`) -> `MeleeAttackGoal.canUse`
///   (`MeleeAttackGoal.java:33-52`) creates the path and `start()` sets the
///   aggressive flag (data 15 bit 4; `Mob.java:1434-1438`; cross-confirmed
///   by `protocol-777/src/pvp.rs:527-535`) -> the scenario closes the door
///   (zombie mid-approach, west of the slab band — support self-check §3)
///   -> `recomputePath` re-runs A*; the door cell is `DOOR_WOOD_CLOSED`
///   -> `WALKABLE_DOOR` (`world/level/pathfinder/WalkNodeEvaluator.java:425` + `PathType.java:11`,
///   malus 0) because the NBT set `canOpenDoors` -> the zombie walks into
///   the slab, is stopped (`horizontalCollision`) -> priority-1
///   `BreakDoorGoal` starts on the next full pass (stage 0).
/// EXPECT: relative to the stage-0 tick S: stages 0..=10 at S+24k-1 (k=0..10,
///   stage 0 on S), ALL at the UPPER half (0,65,0) with `id == zombie` and
///   NOTHING else; at R=S+239: destruction(10) < 2001@lower(data =
///   oak_lower_closed id) < AddEntity(oak_door item x1, cell-center ±0.25,
///   y in [64.0,64.9]) < 1021@upper(data 0) < 2001@upper(data = air 0) —
///   that seq order, all stamped R; both halves observed air in [R,R+2]
///   exactly once each and mirrored air within 10 ticks; >=1 LevelEvent
///   1019 (data 0, global=false) in [S,S+241] and >=1 swing (hand 0, type 1,
///   duration 6) for the zombie in the same window; stage -1 exactly at
///   S+242; the zombie survives; the player is never damaged across the
///   frozen window (it ends ~S+244; the first possible post-break attack is
///   ~S+257+ — see LIMITS).
/// WHY: the float progression `(int)((b/240)*10)` flips exactly at b=24k
///   (self-check §1 re-runs the Java expression in f32); stage -1 lands at
///   S+242 because the `canContinueToUse` cleanup runs only on the FULL
///   `GoalSelector` pass (`GoalSelector.java:90-102`) which
///   `Mob.serverAiStep` (`Mob.java:791-807`) runs every 2nd tick:
///   breakTime is 241 at S+240 and 242 at S+241, first failing cleanup at
///   S+242. P(no 1019 over the 242 rolls) = (19/20)^242 ~ 4.07e-6; P(no
///   acquisition in 150) <= (4/5)^75 ~ 5.4e-8.
/// DETECTS: missing BreakDoorGoal entirely (SmolMC has none — `replication/
///   mobs.rs` zombie AI has no door interaction and `/summon` drops mob NBT
///   (`commands/handlers.rs` SpawnMob without nbt), so the flag row is the
///   parity-failure defect report, not a setup mask — every precondition
///   above is asserted before the behaviour); wrong break time (e.g.
///   200/280); stages at the LOWER half or wrong id; missing/late
///   1019/1021/2001; missing cascade (orphan lower half), missing/duplicated
///   drop, wrong 2001 data (pre-removal state id at the UPPER half instead
///   of air 0, or a missing 2001@lower); early stop (west-drift
///   interruption — the OBSERVED 2/5 flake class, LIMITS); extra stages
///   after the door is gone.
/// LIMITS: the break START tick S is not predictable (acquisition + close
///   race), only its relative sequence; residual flake classes: west-drift
///   interruption — OBSERVED 2/5 runs (D1 @S+226 interrupted with this
///   row's own diagnostic, D4 @S+110; area-doc flake table): a passing
///   stroll roll (1/60 per tick, `RandomStrollGoal.java:47`,
///   `Goal.java:52-54`) can fire ANYWHERE in S..S+242 — the noActionTime
///   gate never fires in-scene (`MobCategory.java:16` + `Mob.java:770-777`,
///   the reset is NOT persistence-gated) and `BreakDoorGoal`/
///   `DoorInteractGoal` set NO control flags, so the GoalSelector MOVE-slot
///   mediation (`GoalSelector.java:110-127`) lets the stroll start with the
///   MOVE slot free; ANY westward target past the 2.0 continue-radius
///   aborts the break early (support self-check §5 keeps the retracted
///   bound's arithmetic as a loose guard only) and the close-the-door
///   race margin ~3.5 ticks (support self-check §3: a >9.5-tick close
///   latency would let the zombie enter the doorway before the slab exists
///   — it is then pushed back west by collision resolution and the break
///   still starts, but the margin is thin); `spawnDestroyParticles` visuals
///   and the async `gameEvent` sound delivery are not asserted; the drop's
///   pop position is random within +-0.25 (`Block.java:392-394`) — bounded,
///   not exact; stock block-state flush tick (R vs R+1) is windowed, not
///   pinned; the observation window freezes at ~S+244 (stop stage + 2) so
///   the post-break re-acquisition walk (~S+257 first attack) stays outside
///   the no-damage assertion.
async fn scenario_hard_break_exact_sequence(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let ds = door_states();
    // Door starts OPEN (acquisition geometry — support module doc).
    build_scene(b, &c, "oak_door", true).await;
    set_difficulty(b, &c, "hard", DIFFICULTY_HARD).await;
    // Preconditions: the open door is mirrored on the client and the player
    // stands in the corridor post.
    assert_eq!(
        mirrored_block(&c, DOOR_LOWER),
        Some(ds.oak_lower_open),
        "PRECONDITION: lower half mirrored as open oak_door[facing=east,half=lower]"
    );
    assert_eq!(
        mirrored_block(&c, DOOR_UPPER),
        Some(ds.oak_upper_open),
        "PRECONDITION: upper half mirrored as open oak_door[facing=east,half=upper]"
    );
    let placed = c.position();
    assert!(
        (placed[0] - PLAYER_POST[0]).abs() < 0.25
            && (placed[1] - PLAYER_POST[1]).abs() < 0.25
            && (placed[2] - PLAYER_POST[2]).abs() < 0.25,
        "PRECONDITION: the player stands in the corridor post: observed {placed:?}"
    );
    let z = summon_zombie(b, &c, ZOMBIE_NBT).await;
    let me = c.entity();

    // Phase 1: acquisition — the aggressive flag witness (bounded window).
    wait_aggressive(b, &c, z.id, 150).await;

    // Phase 2: close the door while the zombie is mid-approach (the race
    // margins are derived in support self-check §3).
    set_door(b, &c, "oak_door", false).await;
    assert_eq!(
        mirrored_block(&c, DOOR_LOWER),
        Some(ds.oak_lower_closed),
        "PRECONDITION: the closed lower half mirrored"
    );
    assert_eq!(
        mirrored_block(&c, DOOR_UPPER),
        Some(ds.oak_upper_closed),
        "PRECONDITION: the closed upper half mirrored"
    );

    // Phase 3: the first destruction stage (start window; the trigger is
    // deterministic modulo the full-pass parity — 1200 ticks is generous).
    let m = c.mark();
    step_until(
        b,
        &c,
        m,
        1200,
        "the HARD zombie starts breaking the closed oak door (first BlockDestruction stage 0 from the zombie at the UPPER half)",
        |ev| {
            block_destructions(ev, z.id)
                .iter()
                .any(|(_, _, _, p)| *p == 0)
        },
    )
    .await;
    let ev1 = c.events_since(m);
    let s = block_destructions(&ev1, z.id)
        .iter()
        .find(|(_, _, _, p)| *p == 0)
        .expect("stage 0 observed by step_until")
        .0;

    // Phase 4: the removal tick (2001@upper data 0 is the exact marker).
    // NOTE: the player is NOT relocated here — `destroyBlockProgress`
    // (`ServerLevel.java:1097-1111`) only reaches players within
    // distSqr < 1024 (32 blocks) of the door, and stages 1..10 + the stop
    // stage still follow; the post-break melee risk is instead bounded by
    // the tight settle below (first possible attack ~S+257 > window end
    // S+244 — see LIMITS).
    step_until(
        b,
        &c,
        m,
        300,
        "the door is removed (LevelEvent 2001 data 0 at the upper half) — \
         a failure HERE with the destruction list ending in -1 before \
         S+239 means a goal-driven drift pulled the zombie past the 2.0 \
         continue-radius and interrupted the break (LIMITS west-drift \
         class; `canContinueToUse`, BreakDoorGoal.java:47)",
        |ev| {
            level_events_full(ev, LEVEL_EVENT_PARTICLES_AND_SOUND_DESTROY_BLOCK)
                .iter()
                .any(|(_, _, pos, data, _)| *pos == DOOR_UPPER && *data == ds.air)
        },
    )
    .await;

    // Phase 5: the stop stage (-1, exactly S+242) and a 2-tick settle.
    step_until(
        b,
        &c,
        m,
        10,
        "the stopped break sends the clearing stage -1 (S+242)",
        |ev| {
            block_destructions(ev, z.id)
                .iter()
                .any(|(_, _, _, p)| *p == -1)
        },
    )
    .await;
    b.tick(2).await;

    let ev = c.events_since(m);
    // (a) The EXACT destruction sequence: 12 packets, exact ticks, all at
    // the UPPER half, none from any other source.
    let mut expected: Vec<(u64, [i32; 3], i8)> = vec![(s, DOOR_UPPER, 0)];
    for k in 1..=10i32 {
        expected.push((
            s + STAGE_INTERVAL as u64 * k as u64 - 1,
            DOOR_UPPER,
            k as i8,
        ));
    }
    expected.push((s + STOP_OFFSET as u64, DOOR_UPPER, -1));
    let destr = block_destructions(&ev, z.id);
    let got: Vec<(u64, [i32; 3], i8)> = destr.iter().map(|(t, _, pos, p)| (*t, *pos, *p)).collect();
    assert_eq!(
        got,
        expected,
        "BlockDestruction sequence from zombie {} (S={s}): stages 0..10 at \
         S+24k-1 (upper half), -1 at S+242, nothing else:\n{}",
        z.id,
        fmt_events(&ev)
    );
    let r = s + REMOVAL_OFFSET as u64;

    // (b) 1019: at least one over the 242 rolled ticks, every one at the
    // upper half with data 0 and global=false, none outside [S, S+241].
    let e1019 = level_events_full(&ev, LEVEL_EVENT_ZOMBIE_WOODEN_DOOR);
    assert!(
        !e1019.is_empty(),
        "the break must emit LevelEvent 1019 (SOUND_ZOMBIE_WOODEN_DOOR, \
         BreakDoorGoal.java:60) at least once over its 242 ticks \
         (P(miss) = (19/20)^242 ~ 4.07e-6):\n{}",
        fmt_events(&ev)
    );
    for (t, _, pos, data, global) in &e1019 {
        assert_eq!(*pos, DOOR_UPPER, "1019 keys on the doorPos (upper half)");
        assert_eq!(*data, 0, "1019 data is 0 (BreakDoorGoal.java:60)");
        assert!(!global, "1019 is not a global event");
        assert!(
            *t >= s && *t <= s + BREAK_TICKS_ROLLED as u64 - 1,
            "1019 at {t} outside the goal's tick range [{s}, {}]",
            s + BREAK_TICKS_ROLLED as u64 - 1
        );
    }

    // (c) The swing animation behind the 1019 rolls: >=1 packet, empty-hand
    // WHACK/6, main hand, within the same window.
    let swings: Vec<(u64, usize, i32, i32, i32, i32)> = swing_animations(&ev)
        .into_iter()
        .filter(|(_, _, e, _, _, _)| *e == z.id)
        .collect();
    assert!(
        !swings.is_empty(),
        "the 1019 rolls must produce ClientboundSwingAnimationPacket(s) for \
         the zombie (empty-hand default WHACK/6, SwingAnimation.java:13):\n{}",
        fmt_events(&ev)
    );
    for (t, _, _, hand, kind, dur) in &swings {
        assert!(
            *t >= s && *t <= s + BREAK_TICKS_ROLLED as u64 - 1,
            "swing at {t} outside [{s}, {}]",
            s + BREAK_TICKS_ROLLED as u64 - 1
        );
        assert_eq!(
            (*hand, *kind, *dur),
            (0, 1, 6),
            "swing must be MAIN_HAND(0)/WHACK(1)/duration 6"
        );
    }

    // (d) 1021: exactly one, at the removal tick, upper half, data 0.
    let e1021 = level_events_full(&ev, LEVEL_EVENT_ZOMBIE_DOOR_CRASH);
    assert_eq!(
        e1021.len(),
        1,
        "exactly one LevelEvent 1021 (SOUND_ZOMBIE_DOOR_CRASH) per break:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        (e1021[0].0, e1021[0].2, e1021[0].3, e1021[0].4),
        (r, DOOR_UPPER, 0, false),
        "1021 at the removal tick, upper half, data 0, non-global"
    );

    // (e) 2001: exactly TWO — the cascade's destroyBlock(lower) emits one at
    // the LOWER half with the PRE-removal state id (Block.java:496-502), and
    // the goal emits one at the UPPER half with the POST-removal air id 0
    // (BreakDoorGoal.java:77). Both stamped R; 2001@lower precedes 1021.
    let e2001 = level_events_full(&ev, LEVEL_EVENT_PARTICLES_AND_SOUND_DESTROY_BLOCK);
    assert_eq!(
        e2001.len(),
        2,
        "exactly two LevelEvent 2001 per break (lower-half cascade + \
         upper-half goal event):\n{}",
        fmt_events(&ev)
    );
    let lower_2001 = e2001
        .iter()
        .find(|(_, _, pos, _, _)| *pos == DOOR_LOWER)
        .expect("2001 at the lower half (spawnDestroyParticles of destroyBlock(lower))");
    let upper_2001 = e2001
        .iter()
        .find(|(_, _, pos, _, _)| *pos == DOOR_UPPER)
        .expect("2001 at the upper half (BreakDoorGoal.java:77)");
    assert_eq!(
        (lower_2001.0, lower_2001.3, lower_2001.4),
        (r, ds.oak_lower_closed, false),
        "2001@lower data is Block.getId(oak_lower_closed) — the state read \
         BEFORE setBlock(air) inside destroyBlock (Level.java:270-272)"
    );
    assert_eq!(
        (upper_2001.0, upper_2001.3, upper_2001.4),
        (r, ds.air, false),
        "2001@upper data is Block.getId(state AFTER removeBlock) = air id 0 \
         (BreakDoorGoal.java:77)"
    );

    // (f) Both halves -> air in the removal window [R, R+2], exactly one
    // observation each (stock batches both into one SectionBlocks packet —
    // the M3 live dump shows it stamped at R itself, while the phase-order
    // derivation predicted R+1; SmolMC may emit per-block updates at R —
    // module doc).
    let up = block_updates_at(&ev, DOOR_UPPER);
    let lo = block_updates_at(&ev, DOOR_LOWER);
    assert_eq!(
        up.len(),
        1,
        "exactly one block-state observation at the upper half:\n{}",
        fmt_events(&ev)
    );
    assert!(
        up[0].0 >= r && up[0].0 <= r + 2 && up[0].1 == ds.air,
        "upper-half state observation is air within [R, R+2]: {:?}",
        up[0]
    );
    assert_eq!(
        lo.len(),
        1,
        "exactly one block-state observation at the lower half (the \
         updateShape cascade — no orphan half):\n{}",
        fmt_events(&ev)
    );
    assert!(
        lo[0].0 >= r && lo[0].0 <= r + 2 && lo[0].1 == ds.air,
        "lower-half state observation is air within [R, R+2]: {:?}",
        lo[0]
    );

    // (g) The within-tick order of the DIRECT packets at R by arrival seq:
    // stage 10 < 2001@lower < AddEntity(item) < 1021 < 2001@upper.
    let d10 = destr
        .iter()
        .find(|(_, _, _, p)| *p == 10)
        .expect("stage 10");
    let items = adds_of(&ev, "item");
    assert_eq!(
        items.len(),
        1,
        "exactly one item AddEntity:\n{}",
        fmt_events(&ev)
    );
    let add_item = items[0];
    assert!(
        add_item.0 >= r && add_item.0 <= r + 2,
        "the door drop lands within [R, R+2]: tick {}",
        add_item.0
    );
    assert!(
        d10.1 < lower_2001.1 && lower_2001.1 < e1021[0].1 && e1021[0].1 < upper_2001.1,
        "removal-tick direct order stage10 < 2001@lower < 1021 < 2001@upper \
         by seq: d10={} 2001lo={} 1021={} 2001up={}",
        d10.1,
        lower_2001.1,
        e1021[0].1,
        upper_2001.1
    );

    // (h) The drop: exactly one item entity, one oak_door, popped near the
    // lower-half center (random +-0.25 x/z, y = 64.5 +-0.25 - itemHalfHeight,
    // Block.java:389-398).
    let drops = dropped_items(&ev);
    assert_eq!(
        drops.len(),
        1,
        "exactly one dropped item (oak_door.json match_block half=lower):\n{}",
        fmt_events(&ev)
    );
    let (drop_id, ipos, stack) = &drops[0];
    assert_eq!(
        *drop_id, add_item.1,
        "the drop is the AddEntity observed above"
    );
    assert_eq!(
        stack.item,
        vanilla::item_id("oak_door"),
        "dropped item is oak_door"
    );
    assert_eq!(stack.count, 1, "exactly one oak_door drops");
    assert!(
        (ipos[0] - 0.5).abs() <= 0.3 && (ipos[2] - 0.5).abs() <= 0.3,
        "drop pops within the lower-half cell (+-0.25 randomised): {ipos:?}"
    );
    assert!(
        ipos[1] >= 64.0 && ipos[1] <= 64.9,
        "drop pops at floor level (y = 64.5 +- 0.25 - itemHalfHeight): {ipos:?}"
    );

    // (i) End state: both halves mirrored to air (bounded poll — the flush
    // tick is windowed above), zombie alive and tracked, no RemoveEntities,
    // and the in-place player never damaged across the frozen window.
    b.until(&c, 10, "both door halves mirror to air", move |st| {
        st.block(DOOR_LOWER) == Some(ds.air) && st.block(DOOR_UPPER) == Some(ds.air)
    })
    .await;
    assert!(
        c.st().entities.contains_key(&z.id),
        "the zombie survives its own door-breaking"
    );
    assert!(
        removed_ticks(&ev, z.id).is_empty(),
        "no RemoveEntities for the zombie"
    );
    assert!(
        damage_ticks(&ev, me).is_empty(),
        "the in-place player is never damaged within the frozen window:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `BreakDoorGoal.canUse` (`BreakDoorGoal.java:34-37`) ends with
///   `!this.isOpen()`; `DoorInteractGoal.isOpen()`
///   (`DoorInteractGoal.java:27-38`) reads the OPEN property at `doorPos`.
///   Zombies never call `setOpen` (only `OpenDoorGoal` does —
///   `OpenDoorGoal.java:24-35`, consumed solely by
///   `AbstractIllager.RaiderOpenDoorGoal`), so a zombie can neither open nor
///   close a door; with the door OPEN the goal can never start and the
///   doorway is plain walkable space (`world/level/pathfinder/WalkNodeEvaluator.java:428-430`:
///   `DOOR_OPEN` + canPassDoors stays walkable).
/// PATH: scene with the door OPEN the whole time -> HARD-gate zombie ->
///   acquisition through the open doorway (LOS at floor level clears the
///   open slabs at the z edges — support self-check §4) -> aggressive flag
///   -> the zombie walks THROUGH the doorway toward the reachable player.
/// EXPECT: the zombie's synced x reaches >= 0.0 (through the doorway —
///   spawn is -2.5), while there are ZERO BlockDestruction packets from it,
///   ZERO 1019/1021/2001, ZERO block-state observations
///   at either door position, both halves stay mirrored OPEN, and the zombie
///   stays tracked. Swings are NOT asserted: the post-crossing attack swings
///   are wire-identical to break swings (both WHACK/6) — the break-specific
///   contract is the absence of destruction packets and level events.
/// WHY: `!isOpen()` gates the whole goal (canUse); with no start there are
///   no stages/events by construction; `setOpen` is unreachable for zombies
///   so the door state cannot change.
/// DETECTS: a zombie that breaks an OPEN door (isOpen gate inverted); a
///   zombie that closes/opens doors (setOpen misuse); a backend whose
///   zombie cannot move at all (this row doubles as the mobility witness
///   for the scene geometry).
/// LIMITS: same acquisition bounds as the main row (150-tick window); the
///   crossing evidence needs the zombie to actually walk through — with the
///   reachable player it paths directly (`MeleeAttackGoal`), not via the
///   rare stroll; AFTER the crossing the zombie legitimately reaches and
///   attacks the player (30-tick settle ≈ 1-2 hits, player survives) —
///   melee damage is owned by the combat slice and NOT asserted here; the
///   row's contract is the door behaviour only.
async fn scenario_open_door_walked_through_never_broken(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let ds = door_states();
    build_scene(b, &c, "oak_door", true).await;
    set_difficulty(b, &c, "hard", DIFFICULTY_HARD).await;
    assert_eq!(
        mirrored_block(&c, DOOR_LOWER),
        Some(ds.oak_lower_open),
        "PRECONDITION: lower half mirrored as open oak_door"
    );
    assert_eq!(
        mirrored_block(&c, DOOR_UPPER),
        Some(ds.oak_upper_open),
        "PRECONDITION: upper half mirrored as open oak_door"
    );
    let z = summon_zombie(b, &c, ZOMBIE_NBT).await;
    let m = c.mark();

    // Positive trigger: acquisition, then the zombie walks through the open
    // doorway toward the player (synced x from -2.5 to >= 0.0).
    wait_aggressive(b, &c, z.id, 150).await;
    b.until(
        &c,
        300,
        &format!(
            "the zombie walks through the open doorway (synced x >= 0.0 from spawn {})",
            ZOMBIE_SPAWN[0]
        ),
        move |st| st.entities.get(&z.id).map_or(false, |e| e.pos[0] >= 0.0),
    )
    .await;
    // A quiet period in which a break could have continued/started.
    b.tick_bulk(30).await;

    let ev = c.events_since(m);
    assert!(
        block_destructions(&ev, z.id).is_empty(),
        "an OPEN door is never broken (BreakDoorGoal.canUse `!isOpen()`):\n{}",
        fmt_events(&ev)
    );
    for kind in [
        LEVEL_EVENT_ZOMBIE_WOODEN_DOOR,
        LEVEL_EVENT_ZOMBIE_DOOR_CRASH,
        LEVEL_EVENT_PARTICLES_AND_SOUND_DESTROY_BLOCK,
    ] {
        assert!(
            level_events_full(&ev, kind).is_empty(),
            "no LevelEvent {kind} while the door stays open and unbroken:\n{}",
            fmt_events(&ev)
        );
    }
    // NOTE: no swing assertion here — after the crossing the zombie
    // legitimately reaches and attacks the player (`MeleeAttackGoal.
    // checkAndPerformAttack` -> `swingForAttack`), and attack swings are
    // wire-identical to break swings (WHACK/6). The break-specific
    // contract is the absence of destruction packets, 1019/1021/2001 and
    // block-state changes below.
    assert!(
        block_updates_at(&ev, DOOR_LOWER).is_empty(),
        "the zombie never changes the lower half (no setOpen for zombies):\n{}",
        fmt_events(&ev)
    );
    assert!(
        block_updates_at(&ev, DOOR_UPPER).is_empty(),
        "the zombie never changes the upper half (no setOpen for zombies):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        mirrored_block(&c, DOOR_LOWER),
        Some(ds.oak_lower_open),
        "lower half still open at the end"
    );
    assert_eq!(
        mirrored_block(&c, DOOR_UPPER),
        Some(ds.oak_upper_open),
        "upper half still open at the end"
    );
    assert!(c.st().entities.contains_key(&z.id), "zombie still tracked");
    c.assert_healthy();
}

dual! {
    hard_zombie_breaks_closed_oak_door_in_the_exact_240_tick_stage_sequence => scenario_hard_break_exact_sequence();
    zombie_with_can_break_doors_walks_through_an_open_door_and_never_opens_or_closes_one => scenario_open_door_walked_through_never_broken();
}
