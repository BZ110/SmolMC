//! Fall death messages not covered by `edge_death_falls`: the water fall
//! location (the `altDamage > 5` branch), trapdoors used as ladders, and
//! assisted / finished falls whose attacker or killer is a mob holding a
//! (named) item. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/damagesource/CombatTracker.java`:
//!   `recordDamage` stores `CombatEntry(source, damage,
//!   FallLocation.getCurrentFallLocation(mob), mob.fallDistance)`.
//!   `getDeathMessage`: killing source with `DeathMessageType.FALL_VARIANTS`
//!   and a non-null `getMostSignificantFall()` → `getFallMessage`.
//!   `getMostSignificantFall`: `result` = the entry BEFORE the largest fall
//!   (fall distance > 0), returned if `bestFall > 5.0F`; otherwise
//!   `alternative` = the entry with a non-null fall location and the
//!   largest damage (strictly larger replaces), returned if `altDamage >
//!   5.0F`; else null.
//!   `getFallMessage(knockOff, killer)`: knock-off is a fall →
//!   `death.fell.accident.<location>`; otherwise attacker = knock-off
//!   causing entity: `attackerName != null && !attackerName.equals(
//!   killerName)` → `death.fell.assist[.item]` with the ATTACKER's main
//!   hand; else killer non-null → `death.fell.finish[.item]` with the
//!   KILLER's main hand; else `death.fell.killer`. `.item` only when that
//!   main-hand stack has `DataComponents.CUSTOM_NAME`
//!   (`getMessageForAssistedFall`).
//! - `world/damagesource/FallLocation.java`: `getCurrentFallLocation` →
//!   `lastClimbablePos` present → `blockToFallLocation` (ladder OR any
//!   `#trapdoors` → `ladder`); else `mob.isInWater()` → `water`; else null.
//! - `world/entity/LivingEntity.java` `onClimbable`: feet block in
//!   `#climbable`, or a `TrapDoorBlock` for which `trapdoorUsableAsLadder`
//!   holds (OPEN, and the block below is a ladder whose FACING equals the
//!   trapdoor's FACING) → `lastClimbablePos = blockPosition()`.
//! - `server/commands/DamageCommand.java`: `by <e>` → causing = direct = e.
//! - `server/level/ServerPlayer.java` `hurtServer` / `world/entity/player/
//!   Player.java` `hurtServer`: damage scales with difficulty when
//!   `scalesWithDifficulty()` (`when_caused_by_living_non_player`, every
//!   type used here); the mob scenarios set NORMAL (no scaling).
//! - `world/entity/Entity.java` `getDisplayName` /
//!   `EntityType.getDescription`: an unnamed zombie's name is the
//!   translatable `entity.minecraft.zombie` (rendered without arguments).

use super::edge_death_common::*;
use super::edge_mobs_support::{Diff, set_difficulty, summon_configured};
use super::pvp_support::{begin_exact, end_exact, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const ZOMBIE: &str = "@e[type=minecraft:zombie,limit=1]";
const Z_POS: [f64; 3] = [6.5, 64.0, 4.5];

fn assert_death(a: &Client, d: &Client, am: usize, dm: usize, want: &str, what: &str) {
    let (a_ev, d_ev) = (a.events_since(am), d.events_since(dm));
    let kill: Vec<String> = kill_messages(&d_ev).into_iter().map(|(_, p)| p).collect();
    assert_eq!(
        health(d),
        0.0,
        "{what}: the victim must be dead; events:\n{}",
        quiet(&d_ev)
    );
    assert_eq!(
        kill,
        vec![want.to_owned()],
        "{what}: victim CombatKill; events:\n{}",
        quiet(&d_ev)
    );
    assert_eq!(
        death_chat(&a_ev),
        vec![want.to_owned()],
        "{what}: attacker death chat"
    );
    a.assert_healthy();
    d.assert_healthy();
}

fn healths(ev: &[Event]) -> Vec<f32> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::Health { health, .. } => Some(health),
            _ => None,
        })
        .collect()
}

// ---- water ----------------------------------------------------------------

/// D at `hp`, a water source at its feet, then `steps` of `/damage`
/// (amount, type, by A?) 12 ticks apart (outside the 10-tick damage
/// cooldown, inside the 300-tick combat window).
async fn water_scenario(b: &Backend, hp: f32, steps: &[(f32, &str, bool)], want: &str) {
    let (a, d) = duelists(b, &[], &[]).await;
    weaken(b, &a, &d, DEFENDER, hp).await;
    b.set_block([2, 64, 0], "water", &[("level", "0")]).await;
    b.tick_bulk(2).await;
    let (am, dm) = (a.mark(), d.mark());
    for (i, &(amount, ty, by_a)) in steps.iter().enumerate() {
        if i > 0 {
            b.tick_bulk(12).await;
        }
        damage(b, &a, DEFENDER, amount, ty, by_a.then_some(ATTACKER)).await;
    }
    b.tick_bulk(2).await;
    assert_death(&a, &d, am, dm, want, "water");
}

/// VANILLA: D stands in water (`isInWater`), no climbable: the entry gets
///   location WATER. `/damage 6 fall` kills a 6-HP D: fall distance 0 → no
///   `result`; `alternative` = that entry with damage 6 > 5 → knock-off is
///   a fall → `death.fell.accident.water`.
/// EXPECT: `death.fell.accident.water[PvpDefender]`.
/// DETECTS: no water fall location, `altDamage >= 5` vs `> 5` confusion,
///   requiring a real fall distance for location messages.
async fn water_fall_damage_6(b: &Backend) {
    water_scenario(
        b,
        6.0,
        &[(6.0, "fall", false)],
        "death.fell.accident.water[PvpDefender]",
    )
    .await;
}
/// VANILLA: same with 5 damage: `altDamage` 5 is not > 5 → null →
///   `getLocalizedDeathMessage` → `death.attack.fall`.
/// EXPECT: `death.attack.fall[PvpDefender]`.
/// DETECTS: location message at exactly 5 damage.
async fn water_fall_damage_5(b: &Backend) {
    water_scenario(
        b,
        5.0,
        &[(5.0, "fall", false)],
        "death.attack.fall[PvpDefender]",
    )
    .await;
}
/// VANILLA: entries [player_attack by A, 6, WATER], [fall 1, WATER]: the
///   alternative is the LARGEST-damage located entry (A's 6), not a fall →
///   attacker A, killer null (the fall has no entity) → `death.fell.assist`.
/// EXPECT: `death.fell.assist[PvpDefender,PvpAttacker]`.
/// DETECTS: the alternative taken as the last/killing entry, ignoring
///   non-fall located entries.
async fn water_assist_by_largest_entry(b: &Backend) {
    water_scenario(
        b,
        7.0,
        &[(6.0, "player_attack", true), (1.0, "fall", false)],
        "death.fell.assist[PvpDefender,PvpAttacker]",
    )
    .await;
}
/// VANILLA: entries [player_attack by A, 6, WATER], [fall 7, WATER]: the
///   lethal fall's 7 > 6 replaces the alternative → a fall knock-off →
///   `death.fell.accident.water`.
/// EXPECT: `death.fell.accident.water[PvpDefender]`.
/// DETECTS: the first located entry kept regardless of damage.
async fn water_larger_fall_entry(b: &Backend) {
    water_scenario(
        b,
        13.0,
        &[(6.0, "player_attack", true), (7.0, "fall", false)],
        "death.fell.accident.water[PvpDefender]",
    )
    .await;
}

// ---- trapdoors ------------------------------------------------------------

type Blocks = Vec<([i32; 3], &'static str, Vec<(&'static str, &'static str)>)>;

fn trapdoor(
    y: i32,
    open: &'static str,
) -> ([i32; 3], &'static str, Vec<(&'static str, &'static str)>) {
    (
        [4, y, 0],
        "oak_trapdoor",
        vec![("facing", "north"), ("half", "bottom"), ("open", open)],
    )
}
/// Ladder below the trapdoor; LadderBlock FACING north is attached to the
/// block at z + 1, FACING south to z - 1.
fn ladder_below(y: i32, facing: &'static str) -> Blocks {
    let support = if facing == "north" {
        [4, y - 1, 1]
    } else {
        [4, y - 1, -1]
    };
    vec![
        (support, "stone", vec![]),
        ([4, y - 1, 0], "ladder", vec![("facing", facing)]),
    ]
}

/// Victim at 5 HP rises beside the column to `peak`, steps into the
/// trapdoor cell (4.5, peak, 0.5) (not on ground), steps back and falls
/// to its own spot (8 blocks or more: damage 5, `bestFall` > 5, index 0 →
/// the fall entry itself, whose location decides).
async fn trapdoor_fall(b: &Backend, blocks: Blocks, peak: f64, want: &str) {
    let (a, d) = duelists(b, &[], &[]).await;
    for (pos, name, props) in blocks {
        b.set_block(pos, name, &props).await;
    }
    b.tick_bulk(2).await;
    weaken(b, &a, &d, DEFENDER, 5.0).await;
    let (am, dm) = (a.mark(), d.mark());
    fall(b, &d, peak, Some([4.5, peak, 0.5]), B_POS).await;
    assert_death(&a, &d, am, dm, want, "trapdoor");
}

/// VANILLA: an OPEN oak trapdoor (FACING north) above a ladder FACING north
///   is climbable (`trapdoorUsableAsLadder`), and `blockToFallLocation`
///   maps every `#trapdoors` block to `ladder`.
/// EXPECT: `death.fell.accident.ladder[PvpDefender]`.
/// DETECTS: trapdoor-ladders not climbable, trapdoors mapped to
///   other_climbable.
/// LIMITS: the trapdoor is touched only at the peak (open FACING north:
///   collision z 13/16..1, clear of the player box z 0.2..0.8).
async fn open_trapdoor_over_ladder(b: &Backend) {
    let y = B_POS[1] as i32 + 8;
    let mut blocks = ladder_below(y, "north");
    blocks.push(trapdoor(y, "true"));
    trapdoor_fall(
        b,
        blocks,
        f64::from(y),
        "death.fell.accident.ladder[PvpDefender]",
    )
    .await;
}
/// VANILLA: the ladder below faces south while the trapdoor faces north:
///   FACING differs → not climbable → no location → bestFall 8 → the fall
///   itself → `death.fell.accident.generic`.
/// EXPECT: `death.fell.accident.generic[PvpDefender]`.
/// DETECTS: ignoring the FACING match.
async fn open_trapdoor_over_mismatched_ladder(b: &Backend) {
    let y = B_POS[1] as i32 + 8;
    let mut blocks = ladder_below(y, "south");
    blocks.push(trapdoor(y, "true"));
    trapdoor_fall(
        b,
        blocks,
        f64::from(y),
        "death.fell.accident.generic[PvpDefender]",
    )
    .await;
}
/// VANILLA: an open trapdoor with air below is not climbable.
/// EXPECT: `death.fell.accident.generic[PvpDefender]`.
/// DETECTS: every open trapdoor treated as a ladder.
async fn open_trapdoor_without_ladder(b: &Backend) {
    let y = B_POS[1] as i32 + 8;
    trapdoor_fall(
        b,
        vec![trapdoor(y, "true")],
        f64::from(y),
        "death.fell.accident.generic[PvpDefender]",
    )
    .await;
}
/// VANILLA: a CLOSED trapdoor over a matching ladder is not climbable
///   (`trapdoorUsableAsLadder` requires OPEN). The victim stands in the
///   trapdoor cell exactly on top of its 3/16 plate (feet at y + 0.1875,
///   touching, not intersecting, so `handleMovePlayer` sees no new
///   collision); fall 8.1875 → damage floor(5.1875) = 5.
/// EXPECT: `death.fell.accident.generic[PvpDefender]`.
/// DETECTS: closed trapdoors counted as ladders.
async fn closed_trapdoor_over_ladder(b: &Backend) {
    let y = B_POS[1] as i32 + 8;
    let mut blocks = ladder_below(y, "north");
    blocks.push(trapdoor(y, "false"));
    trapdoor_fall(
        b,
        blocks,
        f64::from(y) + 0.1875,
        "death.fell.accident.generic[PvpDefender]",
    )
    .await;
}

// ---- mob attackers and killers --------------------------------------------

const NAMED: &str = "{NoAI:1b,PersistenceRequired:1b,Silent:1b,equipment:{mainhand:{id:\"minecraft:diamond_sword\",count:1,components:{\"minecraft:custom_name\":\"Blade\"}}}}";
const UNNAMED: &str = "{NoAI:1b,PersistenceRequired:1b,Silent:1b,equipment:{mainhand:{id:\"minecraft:diamond_sword\",count:1}}}";

/// Duelists, a NoAI zombie holding the item in `nbt`, difficulty NORMAL.
async fn with_zombie(b: &Backend, nbt: &str) -> (Client, Client) {
    let (a, d) = duelists(b, &[], &[]).await;
    summon_configured(b, &a, "zombie", Z_POS, nbt).await;
    set_difficulty(b, &a, Diff::Normal).await;
    (a, d)
}

/// VANILLA: entries [mob_attack by the zombie (1), fall 6 (lethal)]: the
///   knock-off is the zombie's hit; attacker = zombie (named display
///   `entity.minecraft.zombie`), killer null → assist; the zombie's main
///   hand is named "Blade" → `death.fell.assist.item`.
/// EXPECT: `death.fell.assist.item[PvpDefender,entity.minecraft.zombie,
///   chat.square_brackets[Blade]]`.
/// DETECTS: `.item` variants only for player attackers, the item read from
///   the killer instead of the attacker.
async fn zombie_knock_off_assist(b: &Backend) {
    let (a, d) = with_zombie(b, NAMED).await;
    weaken(b, &a, &d, DEFENDER, 4.0).await;
    let (am, dm) = (a.mark(), d.mark());
    damage(b, &a, DEFENDER, 1.0, "mob_attack", Some(ZOMBIE)).await;
    begin_exact(b).await;
    ticks_exact(b, 12).await;
    fall_exact(b, &d, B_POS[1] + 6.0, 3).await;
    settle_exact(b).await;
    end_exact(b).await;
    assert_eq!(
        healths(&d.events_since(dm)),
        vec![3.0, 0.0],
        "PRECONDITION zombie knock-off, then a lethal 6-block fall"
    );
    assert_death(
        &a,
        &d,
        am,
        dm,
        "death.fell.assist.item[PvpDefender,entity.minecraft.zombie,chat.square_brackets[Blade]]",
        "zombie assist",
    );
}

/// Entries [knock-off (10, `knock`), fall 6 (survived, 3), fall 1000 by
/// `killer`]. `knock` is "generic" (no entity) or "zombie" (mob_attack by
/// the zombie).
async fn knock_fall_finish(b: &Backend, nbt: &str, knock: &str, killer: &str, want: &str) {
    let (a, d) = with_zombie(b, nbt).await;
    let (am, dm) = (a.mark(), d.mark());
    match knock {
        "generic" => damage(b, &a, DEFENDER, 10.0, "generic", None).await,
        _ => damage(b, &a, DEFENDER, 10.0, "mob_attack", Some(ZOMBIE)).await,
    }
    begin_exact(b).await;
    ticks_exact(b, 12).await;
    fall_exact(b, &d, B_POS[1] + 6.0, 12).await;
    settle_exact(b).await;
    end_exact(b).await;
    assert_eq!(
        healths(&d.events_since(dm)),
        vec![10.0, 7.0],
        "PRECONDITION knock-off, then a survived 6-block fall"
    );
    damage(b, &a, DEFENDER, 1000.0, "fall", Some(killer)).await;
    b.tick_bulk(2).await;
    assert_death(&a, &d, am, dm, want, "finished fall");
}
/// VANILLA: knock-off generic (no attacker), killer = the zombie (killing
///   fall `by` it) holding the named sword → `death.fell.finish.item`.
/// EXPECT: `death.fell.finish.item[PvpDefender,entity.minecraft.zombie,
///   chat.square_brackets[Blade]]`.
/// DETECTS: finish variants only for player killers.
async fn zombie_finishes_named(b: &Backend) {
    knock_fall_finish(
        b,
        NAMED,
        "generic",
        ZOMBIE,
        "death.fell.finish.item[PvpDefender,entity.minecraft.zombie,chat.square_brackets[Blade]]",
    )
    .await;
}
/// VANILLA: as above with an UNNAMED diamond sword: no CUSTOM_NAME → the
///   plain variant.
/// EXPECT: `death.fell.finish[PvpDefender,entity.minecraft.zombie]`.
/// DETECTS: `.item` for any held item, not just named ones.
async fn zombie_finishes_unnamed(b: &Backend) {
    knock_fall_finish(
        b,
        UNNAMED,
        "generic",
        ZOMBIE,
        "death.fell.finish[PvpDefender,entity.minecraft.zombie]",
    )
    .await;
}
/// VANILLA: the zombie both knocks off and kills: `attackerName.equals(
///   killerName)` (same entity, equal display components) → NOT assist →
///   finish with the killer's named item.
/// EXPECT: `death.fell.finish.item[PvpDefender,entity.minecraft.zombie,
///   chat.square_brackets[Blade]]`.
/// DETECTS: "assisted by X" when X also finished the victim.
async fn zombie_knocks_off_and_finishes(b: &Backend) {
    knock_fall_finish(
        b,
        NAMED,
        "zombie",
        ZOMBIE,
        "death.fell.finish.item[PvpDefender,entity.minecraft.zombie,chat.square_brackets[Blade]]",
    )
    .await;
}
/// VANILLA: the zombie knocks off, player A (empty hand) kills with a fall
///   `by` A: attacker zombie ≠ killer A → assist, item from the ATTACKER
///   (the zombie's Blade), not from A.
/// EXPECT: `death.fell.assist.item[PvpDefender,entity.minecraft.zombie,
///   chat.square_brackets[Blade]]`.
/// DETECTS: crediting the killer instead of the knock-off attacker.
async fn zombie_knocks_off_player_finishes(b: &Backend) {
    knock_fall_finish(
        b,
        NAMED,
        "zombie",
        ATTACKER,
        "death.fell.assist.item[PvpDefender,entity.minecraft.zombie,chat.square_brackets[Blade]]",
    )
    .await;
}

super::edge_mobs_support::dual! {
    water_fall_damage_6_accident_water / stock_water_fall_damage_6_accident_water => water_fall_damage_6();
    water_fall_damage_5_plain_fall / stock_water_fall_damage_5_plain_fall => water_fall_damage_5();
    water_largest_located_entry_assist / stock_water_largest_located_entry_assist => water_assist_by_largest_entry();
    water_larger_fall_entry_wins / stock_water_larger_fall_entry_wins => water_larger_fall_entry();
    open_trapdoor_over_ladder_is_ladder / stock_open_trapdoor_over_ladder_is_ladder => open_trapdoor_over_ladder();
    open_trapdoor_over_mismatched_ladder_generic / stock_open_trapdoor_over_mismatched_ladder_generic => open_trapdoor_over_mismatched_ladder();
    open_trapdoor_without_ladder_generic / stock_open_trapdoor_without_ladder_generic => open_trapdoor_without_ladder();
    closed_trapdoor_over_ladder_generic / stock_closed_trapdoor_over_ladder_generic => closed_trapdoor_over_ladder();
    zombie_knock_off_assist_item / stock_zombie_knock_off_assist_item => zombie_knock_off_assist();
    zombie_finishes_fall_named_item / stock_zombie_finishes_fall_named_item => zombie_finishes_named();
    zombie_finishes_fall_unnamed_item / stock_zombie_finishes_fall_unnamed_item => zombie_finishes_unnamed();
    zombie_knocks_off_and_finishes_is_finish / stock_zombie_knocks_off_and_finishes_is_finish => zombie_knocks_off_and_finishes();
    zombie_knocks_off_player_finishes_assist_item / stock_zombie_knocks_off_player_finishes_assist_item => zombie_knocks_off_player_finishes();
}
