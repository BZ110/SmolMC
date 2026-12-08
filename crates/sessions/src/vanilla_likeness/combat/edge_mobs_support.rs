//! Shared setup for the mob-attack and difficulty edge cases
//! (`edge_mobs_*`). Status: awaiting independent validation.
//!
//! The scenarios run on both backends (`harness::backend::Backend`): every
//! SmolMC `#[tokio::test]` has a `#[ignore]`d stock witness that runs the same
//! scenario against unmodified vanilla 26.3.
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `world/entity/player/Player.java` `hurtServer`: when
//!   `source.scalesWithDifficulty()` the damage becomes 0 (PEACEFUL),
//!   `Math.min(d / 2.0F + 1.0F, d)` (EASY), unchanged (NORMAL) or
//!   `d * 3.0F / 2.0F` (HARD), and a result of exactly 0 returns false before
//!   `LivingEntity.hurtServer` runs.
//! - `world/damagesource/DamageSource.java` `scalesWithDifficulty`:
//!   `when_caused_by_living_non_player` scales only when the causing entity
//!   is a LivingEntity that is not a Player; `always` always scales.
//!   `unz/data/minecraft/damage_type/{mob_attack,arrow}.json`:
//!   `when_caused_by_living_non_player`; `{explosion,player_explosion}.json`:
//!   `always`.
//! - `world/level/ExplosionDamageCalculator.java` `getEntityDamageAmount`,
//!   `world/level/ServerExplosion.java` `hurtEntities` / `getSeenPercent`.
//! - `server/commands/SummonCommand.java`: `/summon <type> <pos> <nbt>`
//!   passes `finalize = false`, so a summoned mob gets no `finalizeSpawn`
//!   (no random equipment, no baby roll, no random attribute bonus). The
//!   stock witnesses always pass an NBT argument for that reason.
//!
//! ENVIRONMENT (both backends): survival victim at `A_POS` facing +x, empty
//! inventory unless listed, no natural regeneration (SmolMC: food 17 and
//! saturation 0, which `FoodData.tick` never heals from; stock: gamerule
//! `natural_health_regeneration false`), time 18000 (night, so undead do not
//! burn: `Mob.isSunBurnTick` needs `level.isBrightOutside()`), stock gamerule
//! `spawn_monsters false` (no natural monster can interfere; SmolMC has no
//! natural spawner).
use super::pvp_support::equip;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::last_difficulty;

pub(super) const VICTIM: &str = "Victim";

/// `world/Difficulty.java` ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Diff {
    Peaceful,
    Easy,
    Normal,
    Hard,
}
impl Diff {
    pub(super) fn name(self) -> &'static str {
        match self {
            Diff::Peaceful => "peaceful",
            Diff::Easy => "easy",
            Diff::Normal => "normal",
            Diff::Hard => "hard",
        }
    }
    pub(super) fn id(self) -> u8 {
        match self {
            Diff::Peaceful => 0,
            Diff::Easy => 1,
            Diff::Normal => 2,
            Diff::Hard => 3,
        }
    }
}

/// Bit-faithful port of the `Player.hurtServer` difficulty scaling (float
/// arithmetic, same operation order).
pub(super) fn scaled(damage: f32, diff: Diff) -> f32 {
    match diff {
        Diff::Peaceful => 0.0,
        Diff::Easy => (damage / 2.0_f32 + 1.0_f32).min(damage),
        Diff::Normal => damage,
        Diff::Hard => damage * 3.0_f32 / 2.0_f32,
    }
}

/// `ExplosionDamageCalculator.getEntityDamageAmount` with `Entity.distanceToSqr(Vec3)`
/// (`dx*dx + dy*dy + dz*dz` from the entity's feet position).
pub(super) fn explosion_damage(
    center: [f64; 3],
    feet: [f64; 3],
    radius: f32,
    exposure: f32,
) -> f32 {
    let double_radius = radius * 2.0_f32;
    let dx = feet[0] - center[0];
    let dy = feet[1] - center[1];
    let dz = feet[2] - center[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt() / f64::from(double_radius);
    let pow = (1.0 - dist) * f64::from(exposure);
    ((pow * pow + pow) / 2.0 * 7.0 * f64::from(double_radius) + 1.0) as f32
}

/// `LivingEntity.setHealth`: `Mth.clamp(health, 0, getMaxHealth())` of
/// `getHealth() - damage` (unarmoured: `CombatRules.getDamageAfterAbsorb`
/// with armour 0 multiplies by exactly 1.0; no effects, no absorption).
pub(super) fn health_after(start: f32, damage: f32) -> f32 {
    (start - damage).clamp(0.0, 20.0)
}

/// `BlocksAttacks.ItemDamageFunction(3, 1, 1).apply` of `Items.SHIELD`.
pub(super) fn shield_wear(blocked: f32) -> i32 {
    if blocked < 3.0 {
        0
    } else {
        (1.0_f32 + 1.0_f32 * blocked).floor() as i32
    }
}

/// Sets the difficulty on either backend and proves it with a
/// `ClientboundChangeDifficultyPacket`. EASY is the dedicated-server default
/// (`DedicatedServerProperties.java:125`), where `/difficulty easy` would
/// fail with `commands.difficulty.failure`, so EASY is not set. The stock
/// witness checks the join-time ChangeDifficulty(1) (`PlayerList.java:168`).
/// SmolMC never sends ChangeDifficulty (see the area doc); gating its EASY
/// tests on that packet would hide every EASY mob result behind one protocol
/// defect, so on SmolMC the EASY scenarios rely on the vanilla default and a
/// different internal difficulty shows up as a damage discrepancy.
pub(super) async fn set_difficulty(b: &Backend, v: &Client, diff: Diff) {
    if diff == Diff::Easy {
        if b.is_stock() {
            assert_eq!(
                v.observed_difficulty(),
                Some(1),
                "PRECONDITION: a joining player receives ChangeDifficulty(EASY = 1)"
            );
        }
        return;
    }
    match b {
        Backend::SmolMc(s) => s.set_difficulty(v, diff.name(), diff.id()).await,
        Backend::Stock(s) => {
            s.difficulty(diff.name()).await;
            let id = diff.id();
            b.until(
                v,
                10,
                "PRECONDITION: ChangeDifficulty after /difficulty",
                move |st| last_difficulty(&st.events) == Some(id),
            )
            .await;
        }
    }
}

/// Joins the victim, freezes stock time, applies the ENVIRONMENT above and the
/// difficulty, places the victim at `A_POS` facing +x and gives it exactly
/// `items`. Ends with the victim at 20 health.
pub(super) async fn arena(b: &Backend, diff: Diff, items: &[(usize, &str, i32)]) -> Client {
    let v = b.join(VICTIM).await;
    b.freeze().await;
    match b {
        Backend::Stock(s) => {
            s.run(
                "gamerule natural_health_regeneration false",
                "natural_health_regeneration",
            )
            .await;
            s.run("gamerule spawn_monsters false", "spawn_monsters")
                .await;
            s.time_set(18_000).await;
            s.step(1).await;
        }
        Backend::SmolMc(s) => s.fixture_time(18_000, true).await,
    }
    set_difficulty(b, &v, diff).await;
    b.move_player(&v, VICTIM, A_POS, Some((YAW_POS_X, 0.0)))
        .await;
    v.send_all(vec![
        out::move_pos_rot(A_POS, YAW_POS_X, 0.0, true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    equip(b, &v, VICTIM, items).await;
    if let Backend::SmolMc(s) = b {
        s.fixture_vitals(&v, 20.0, 17, 0.0, 0.0).await;
    }
    b.tick_bulk(2).await;
    assert_health(&v, 20.0, "PRECONDITION: victim starts at full health");
    v.assert_healthy();
    v
}

/// Spawns a mob as vanilla's `/summon <type> <pos> <nbt>` would: on stock
/// with `stock_nbt` (always at least `PersistenceRequired`, so no
/// `finalizeSpawn` randomness), on SmolMC through `fixture_mob`. Returns the
/// entity id as observed by `obs`.
pub(super) async fn summon(
    b: &Backend,
    obs: &Client,
    kind: &str,
    pos: [f64; 3],
    stock_nbt: &str,
) -> i32 {
    match b {
        Backend::SmolMc(s) => {
            let id = s.fixture_mob(kind, pos).await;
            s.tick(1).await;
            id
        }
        Backend::Stock(_) => stock_summon(b, obs, kind, pos, stock_nbt).await,
    }
}

/// A summon whose NBT configures behaviour SmolMC's spawn API cannot express
/// (NoAI, ignition, held equipment). On SmolMC this is a MISSING
/// FUNCTIONALITY fixture failure; the vanilla assertion after it still runs
/// on stock.
pub(super) async fn summon_configured(
    b: &Backend,
    obs: &Client,
    kind: &str,
    pos: [f64; 3],
    nbt: &str,
) -> i32 {
    match b {
        Backend::SmolMc(_) => panic!(
            "MISSING FUNCTIONALITY: cannot spawn {kind} with NBT {nbt} (vanilla `/summon minecraft:{kind} ... {nbt}`, \
             SummonCommand.createEntity → EntityType.loadEntityRecursive); Service::spawn_mob takes only a kind and a position"
        ),
        Backend::Stock(_) => stock_summon(b, obs, kind, pos, nbt).await,
    }
}

async fn stock_summon(b: &Backend, obs: &Client, kind: &str, pos: [f64; 3], nbt: &str) -> i32 {
    let Backend::Stock(s) = b else { unreachable!() };
    let want = vanilla::entity_type(kind);
    let mark = obs.mark();
    s.summon(&format!("minecraft:{kind}"), pos, Some(nbt)).await;
    s.step(1).await;
    obs.events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind: k, .. } if k == want => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("stock summon {kind} did not emit AddEntity"))
}

/// Main-hand item of entity `id` as last sent by `ClientboundSetEquipmentPacket`
/// (`EquipmentSlot.MAINHAND` ordinal 0); "air" when never sent
/// (`ServerEntity.sendPairingData` only sends non-empty equipment).
pub(super) fn mainhand(c: &Client, id: i32) -> String {
    let ev = c.st().events.clone();
    let mut item = "air".to_string();
    for e in ev {
        if let Cb::Equipment { id: target, slots } = &e.pkt
            && *target == id
        {
            for (slot, stack) in slots {
                if *slot == 0 {
                    item = stack.name().to_string();
                }
            }
        }
    }
    item
}

/// `Mob.DATA_MOB_FLAGS_ID` (index 15: Entity 0-7, LivingEntity 8-14) of a
/// tracked mob; bit 4 = `MOB_FLAG_AGGRESSIVE`.
pub(super) fn mob_flags(c: &Client, id: i32) -> i8 {
    match c.st().entities.get(&id).and_then(|e| e.meta.get(&15)) {
        Some(MetaValue::Byte(b)) => *b,
        None => 0,
        other => panic!("unexpected Mob flags {other:?}"),
    }
}
pub(super) const MOB_FLAG_AGGRESSIVE: i8 = 4;

/// `ClientboundSwingAnimationPacket` entity ids with arrival ticks.
pub(super) fn swings(ev: &[Event]) -> Vec<(i32, u64)> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::SWING_ANIMATION)
        .map(|e| {
            (
                crate::vanilla_likeness::harness::codec::Rd::new(&e.raw)
                    .varint()
                    .expect("SwingAnimation entity id"),
                e.tick,
            )
        })
        .collect()
}

/// Damage-type registry index as synchronised in configuration.
pub(super) fn dmg_type(c: &Client, name: &str) -> i32 {
    c.st()
        .registry_index("minecraft:damage_type", &format!("minecraft:{name}"))
        .unwrap_or_else(|| panic!("damage_type registry lacks minecraft:{name}"))
}

/// DamageEvents for `victim` with their arrival ticks:
/// (tick, type, cause, direct).
pub(super) fn hits(ev: &[Event], victim: i32) -> Vec<(u64, i32, i32, i32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::DamageEvent {
                id,
                source_type,
                cause,
                direct,
                ..
            } if id == victim => Some((e.tick, source_type, cause, direct)),
            _ => None,
        })
        .collect()
}

/// Ticks at which entities of `kind` were added, with id and velocity.
pub(super) fn adds(ev: &[Event], kind: &str) -> Vec<(u64, i32, [f64; 3])> {
    let want = vanilla::entity_type(kind);
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, vel, .. } if kind == want => Some((e.tick, id, vel)),
            _ => None,
        })
        .collect()
}

/// Ticks of a named sound, as `ClientboundSoundPacket` or
/// `ClientboundSoundEntityPacket` (registry reference or inline identifier).
pub(super) fn sound_ticks(ev: &[Event], name: &str) -> Vec<u64> {
    let id = vanilla::sound(name);
    let inline = format!("minecraft:{name}");
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Sound {
                sound, inline: i, ..
            }
            | Cb::SoundEntity {
                sound, inline: i, ..
            } if i.as_deref().map_or(*sound == id, |n| n == inline) => Some(e.tick),
            _ => None,
        })
        .collect()
}

/// `Cb::Explode` packets: (tick, center, radius).
pub(super) fn explosions(ev: &[Event]) -> Vec<(u64, [f64; 3], f32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::Explode { center, radius, .. } => Some((e.tick, center, radius)),
            _ => None,
        })
        .collect()
}

/// `LivingEntity.DATA_LIVING_ENTITY_FLAGS` (index 8) of the client's own
/// entity: bit 1 using item, bit 2 off hand.
pub(super) fn own_living_flags(c: &Client) -> i8 {
    match c.st().self_meta.get(&8) {
        Some(MetaValue::Byte(b)) => *b,
        _ => 0,
    }
}

/// Raises the off-hand shield (`ServerboundUseItemPacket`, hand 1 = OFF_HAND)
/// facing +x and waits past `BlocksAttacks.blockDelayTicks` (round(0.25·20) = 5).
pub(super) async fn raise_shield(b: &Backend, v: &Client) {
    v.send_all(vec![
        out::use_item(1, 1, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(8).await;
    // Stock only: SmolMC does not echo the user's own living flags, and the
    // blocking itself is what the tests assert.
    if b.is_stock() {
        assert_eq!(
            own_living_flags(v) & 0x03,
            0x03,
            "PRECONDITION: victim is using its off-hand shield (living flags {:#x})",
            own_living_flags(v)
        );
    }
}

/// Switches the victim's game mode (`/gamemode` on stock, `fixture_game_mode` on SmolMC).
pub(super) async fn set_mode(b: &Backend, v: &Client, mode: &str, id: u8) {
    match b {
        Backend::Stock(s) => {
            s.run(
                &format!("gamemode {mode} {VICTIM}"),
                &format!("Set {VICTIM}'s game mode to"),
            )
            .await;
        }
        Backend::SmolMc(s) => s.fixture_game_mode(v, id).await,
    }
}

/// Generates one SmolMC test and one stock witness per scenario call.
macro_rules! dual {
    ($($(#[$m:meta])* $smol:ident / $stock:ident => $scenario:ident ( $($arg:expr),* );)*) => {$(
        $(#[$m])*
        #[tokio::test(start_paused = true)]
        async fn $smol() {
            let b = Backend::smolmc(Spec::survival()).await;
            $scenario(&b $(, $arg)*).await;
        }
        $(#[$m])*
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            $scenario(&b $(, $arg)*).await;
        }
    )*};
}
pub(super) use dual;

#[test]
fn edge_mobs_formula_self_check() {
    // Player.hurtServer: 3 → 2.5 / 3 / 4.5; 1 → min(1.5, 1) = 1 on EASY.
    assert_eq!(
        [
            scaled(3.0, Diff::Easy),
            scaled(3.0, Diff::Normal),
            scaled(3.0, Diff::Hard),
            scaled(3.0, Diff::Peaceful)
        ],
        [2.5, 3.0, 4.5, 0.0]
    );
    assert_eq!(scaled(1.0, Diff::Easy), 1.0);
    // Creeper radius 3 at distance 4: pow = 1/3 → (1/9 + 1/3)/2·42 + 1 = 10.333333.
    let d = explosion_damage([4.5, 64.0, 0.5], A_POS, 3.0, 1.0);
    assert!((d - 10.333_333).abs() < 1e-5, "{d}");
    assert_eq!(shield_wear(2.5), 0);
    assert_eq!(shield_wear(3.0), 4);
    assert_eq!(shield_wear(4.5), 5);
}
