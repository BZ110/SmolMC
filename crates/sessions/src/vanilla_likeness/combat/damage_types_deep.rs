//! Deep behavioral parity tests for environmental/special damage types,
//! 26.3 combat weapons & projectiles, Totem of Undying hand priority, and
//! enchantment combat effects.
//!
//! Status: Awaiting validation.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - `world/level/block/CactusBlock.java`: `entityInside` (127-129, 1.0F `cactus`).
//! - `world/level/block/SweetBerryBushBlock.java`: `entityInside` (90-113, `AGE != 0`
//!   and horizontal speed >= `0.003F` -> 1.0F `sweet_berry_bush`).
//! - `world/entity/LivingEntity.java`: `baseTick` `isInWall` (424-425, 1.0F `in_wall`),
//!   `onBelowWorld` (2318-2319, 4.0F `out_of_world`), `aiStep` freezing (3334-3345,
//!   1.0F `freeze` every 40 ticks at `ticksFrozen >= 140`), `canFreeze` (4269-4287,
//!   `ItemTags.FREEZE_IMMUNE_WEARABLES`), `checkTotemDeathProtection` (1510-1547).
//! - `world/entity/Entity.java`: `DATA_TICKS_FROZEN` (271, index 7), `checkBelowWorld`
//!   (630-634, `y < minY - 64`), `isInWall` (2450-2462), `isSteppingCarefully` (2966),
//!   `getTicksRequiredToFreeze` (3112, 140).
//! - `world/level/block/Blocks.java`: `GLASS` `.isSuffocating(Blocks::never)` (273).
//! - `world/level/block/MagmaBlock.java`: `stepOn` (17-20, 1.0F `hot_floor` unless
//!   `isSteppingCarefully`).
//! - `world/level/block/PowderSnowBlock.java`: `entityInside` (57-84) +
//!   `world/entity/InsideBlockEffectType.java` `FREEZE` (8-13).
//! - `world/effect/HealOrHarmMobEffect.java`: `applyEffectTick` (`magic`, `6 << amp`),
//!   `applyInstantaneousEffect` (`indirect_magic`, `(int)(scale * (6 << amp) + 0.5)`).
//! - `world/entity/projectile/throwableitemprojectile/ThrownSplashPotion.java`:
//!   `onHitAsPotion` (43-87).
//! - `world/level/ServerExplosion.java`, `ExplosionDamageCalculator.java`,
//!   `world/entity/item/PrimedTnt.java`, `world/level/block/TntBlock.java`.
//! - `world/item/MaceItem.java` (31, 49-126, 210-217) + `world/entity/player/Player.java`
//!   `attack` (920-975).
//! - `world/item/Item.java` `spear` (542-544), `world/item/component/PiercingWeapon.java`
//!   (71-98), `server/network/ServerGamePacketListenerImpl.java` `case STAB` (1468-1481).
//! - `world/item/WindChargeItem.java` (29-42),
//!   `world/entity/projectile/hurtingprojectile/windcharge/{WindCharge,AbstractWindCharge}.java`,
//!   `server/level/ServerPlayer.java` `onExplosionHit` (1490-1495),
//!   `world/level/block/{LeverBlock,ButtonBlock,DoorBlock,TrapDoorBlock}.java` `onExplosionHit`.
//! - `world/item/CrossbowItem.java` (39, 65-108, 172-189, 202-244).
//! - `world/item/TridentItem.java` (34-36, 61-93) +
//!   `world/entity/projectile/arrow/ThrownTrident.java` (133-171).
//! - `world/item/component/DeathProtection.java`, `world/entity/EntityEvent.java`.
//! - `data/minecraft/enchantment/{smite,sharpness,fire_aspect,knockback,protection,feather_falling}.json`.
//! - `core/component/DataComponentPatch.java` `DELIMITED_STREAM_CODEC` (63-70) &
//!   `world/item/ItemStack.java` `OPTIONAL_UNTRUSTED_STREAM_CODEC` (1249).

use super::formulas::*;
use super::*;
use crate::vanilla_likeness::harness::codec::Wr;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::vanilla::{self, play_sb as sb};

fn send_step(c: &Client, pos: [f64; 3], on_ground: bool) {
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, on_ground), out::client_tick_end()]);
}

async fn step(s: &Server, c: &Client, pos: [f64; 3], on_ground: bool) {
    send_step(c, pos, on_ground);
    s.tick(1).await;
}

/// Exact synced `minecraft:damage_type` registry ID; panics if absent.
fn damage_type_id(c: &Client, entry: &str) -> i32 {
    c.st()
        .registry_index("minecraft:damage_type", entry)
        .unwrap_or_else(|| panic!("synced minecraft:damage_type registry missing {entry}"))
}

fn matching_damage_ticks(c: &Client, ev: &[Event], victim: i32, entry: &str) -> Vec<u64> {
    let want = damage_type_id(c, entry);
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::DamageEvent {
                id, source_type, ..
            } if id == victim && source_type == want => Some(e.tick),
            _ => None,
        })
        .collect()
}

fn potion_id(name: &str) -> i32 {
    vanilla::POTIONS
        .iter()
        .position(|p| *p == name)
        .unwrap_or_else(|| panic!("unknown vanilla potion {name:?}")) as i32
}

/// Encodes `ServerboundSetCreativeModeSlotPacket` (`ItemStack.OPTIONAL_UNTRUSTED_STREAM_CODEC`,
/// `DataComponentPatch.DELIMITED_STREAM_CODEC`) with a `potion_contents` component.
fn creative_slot_potion(slot: i16, item: &str, potion: &str) -> Vec<u8> {
    let mut payload = Wr::default();
    payload.bool(true).varint(potion_id(potion)); // Optional<Holder<Potion>>
    payload.bool(false); // Optional<Integer> custom_color
    payload.varint(0); // List<MobEffectInstance> custom_effects
    payload.bool(false); // Optional<String> custom_name

    let mut w = Wr::packet(sb::SET_CREATIVE_MODE_SLOT);
    w.i16(slot)
        .varint(1)
        .varint(vanilla::item_id(item))
        .varint(1)
        .varint(0)
        .varint(vanilla::component_id("potion_contents"))
        .varint(payload.0.len() as i32)
        .raw(&payload.0);
    w.finish()
}

/// Encodes `ServerboundSetCreativeModeSlotPacket` (`DataComponentPatch.DELIMITED_STREAM_CODEC`)
/// with an `enchantments` component (`ItemEnchantments.STREAM_CODEC`).
fn creative_slot_enchanted(c: &Client, slot: i16, item: &str, enchants: &[(&str, i32)]) -> Vec<u8> {
    let mut payload = Wr::default();
    payload.varint(enchants.len() as i32);
    for &(name, level) in enchants {
        let full = if name.starts_with("minecraft:") {
            name.to_owned()
        } else {
            format!("minecraft:{name}")
        };
        let id = c
            .st()
            .registry_index("minecraft:enchantment", &full)
            .unwrap_or_else(|| panic!("synced minecraft:enchantment registry missing {full}"));
        payload.varint(id).varint(level);
    }

    let mut w = Wr::packet(sb::SET_CREATIVE_MODE_SLOT);
    w.i16(slot)
        .varint(1)
        .varint(vanilla::item_id(item))
        .varint(1)
        .varint(0)
        .varint(vanilla::component_id("enchantments"))
        .varint(payload.0.len() as i32)
        .raw(&payload.0);
    w.finish()
}

async fn apply_creative_slot(s: &Server, c: &Client, pkt: Vec<u8>) {
    let prev = c.st().game_mode.unwrap_or(0) as u8;
    if prev != 1 {
        s.fixture_game_mode(c, 1).await;
    }
    c.send(pkt);
    s.tick(2).await;
    if prev != 1 {
        s.fixture_game_mode(c, prev).await;
        s.tick(1).await;
    }
}

fn full_diamond_armor() -> [(usize, &'static str, i32); 4] {
    [
        (HEAD, "diamond_helmet", 1),
        (CHEST, "diamond_chestplate", 1),
        (LEGS, "diamond_leggings", 1),
        (FEET, "diamond_boots", 1),
    ]
}

fn ticks_frozen_in(ev: &[Event], entity: i32) -> Vec<i32> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == entity => {
                values.iter().find_map(|(k, v)| match (k, v) {
                    (7, MetaValue::Int(t)) => Some(*t),
                    _ => None,
                })
            }
            _ => None,
        })
        .collect()
}

fn has_any_sound(ev: &[Event], name: &str) -> bool {
    let full = format!("minecraft:{name}");
    let id = vanilla::sound(name);
    ev.iter().any(|e| match &e.pkt {
        Cb::Sound { sound, inline, .. } | Cb::SoundEntity { sound, inline, .. } => {
            *sound == id || inline.as_deref() == Some(full.as_str())
        }
        _ => false,
    })
}

async fn solo_survival(name: &str, items: &[(usize, &str, i32)]) -> (Server, Client) {
    let s = Server::start(Spec::survival()).await;
    let a = s.join(name).await;
    s.tick(2).await;
    place(&a, A_POS, YAW_POS_X, true);
    s.tick(1).await;
    place(&a, A_POS, YAW_POS_X, true);
    s.tick(1).await;
    s.fixture_inventory(&a, items).await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    s.tick(2).await;
    (s, a)
}

// ============================================================================
// 1. Environmental & Uncovered Behavioral Damage Types
// ============================================================================

/// VANILLA: `world/level/block/CactusBlock.java:31,127-129` (`SHAPE_COLLISION`
/// height 15/16, `entityInside` calls `entity.hurt(level.damageSources().cactus(), 1.0F)`).
/// EXPECT: stepping onto a cactus top (`y = 64.9375`, intersecting the `[2, 64, 0]`
///   block volume) emits `DamageEvent` with exact synced `minecraft:cactus` ID and
///   reduces health from `20.0` to `19.0`.
/// DETECTS: missing cactus contact damage, wrong damage amount, or wrong damage type.
#[tokio::test(start_paused = true)]
async fn cactus_contact_deals_one_damage_with_cactus_type() {
    let (s, a) = solo_survival("CactusProbe", &[]).await;
    s.fixture_block([2, 63, 0], "sand", &[]).await;
    s.fixture_block([2, 64, 0], "cactus", &[]).await;
    s.tick(1).await;

    let mark = a.mark();
    step(&s, &a, [2.5, 64.9375, 0.5], true).await;
    s.tick(3).await;

    let ev = a.events_since(mark);
    let hits = matching_damage_ticks(&a, &ev, a.entity(), "minecraft:cactus");
    assert!(
        !hits.is_empty(),
        "expected minecraft:cactus DamageEvent on cactus contact:\n{}",
        quiet(&ev)
    );
    assert_health(&a, 19.0, "single cactus contact hit deals 1.0 damage");
    a.assert_healthy();
}

/// VANILLA: `world/level/block/SweetBerryBushBlock.java:90-113` (`entityInside`):
/// when `AGE == 0` no damage is dealt; when `AGE != 0` and horizontal movement
/// `|dx| >= 0.003F || |dz| >= 0.003F`, calls `hurtServer(sweetBerryBush(), 1.0F)`.
/// EXPECT: walking horizontally through `sweet_berry_bush[age=0]` leaves health at
///   `20.0` with zero `DamageEvent`; walking horizontally through `sweet_berry_bush[age=1]`
///   emits `DamageEvent` with synced `minecraft:sweet_berry_bush` ID and deals `1.0` dmg.
/// DETECTS: age-0 bush hurting players, missing movement check, missing berry bush damage,
///   or wrong damage type.
#[tokio::test(start_paused = true)]
async fn sweet_berry_bush_age_zero_safe_while_age_one_hurts_on_movement() {
    let (s, a) = solo_survival("BerryProbe", &[]).await;
    s.fixture_block([3, 64, 0], "sweet_berry_bush", &[("age", "0")])
        .await;
    s.fixture_block([6, 64, 0], "sweet_berry_bush", &[("age", "1")])
        .await;
    s.tick(1).await;

    // Walk through age=0 bush: must deal zero damage.
    let m0 = a.mark();
    for x in [2.6, 3.1, 3.5, 3.9, 4.4] {
        step(&s, &a, [x, 64.0, 0.5], true).await;
    }
    let ev0 = a.events_since(m0);
    assert_health(
        &a,
        20.0,
        "moving inside sweet_berry_bush[age=0] must deal 0 damage",
    );
    assert!(
        damage_events(&ev0, a.entity()).is_empty(),
        "sweet_berry_bush[age=0] must emit no DamageEvent:\n{}",
        quiet(&ev0)
    );

    // Walk through age=1 bush: must emit minecraft:sweet_berry_bush and deal 1.0 damage.
    let m1 = a.mark();
    for x in [5.6, 6.1, 6.5, 6.9] {
        step(&s, &a, [x, 64.0, 0.5], true).await;
    }
    s.tick(2).await;
    let ev1 = a.events_since(m1);
    let hits = matching_damage_ticks(&a, &ev1, a.entity(), "minecraft:sweet_berry_bush");
    assert!(
        !hits.is_empty(),
        "expected minecraft:sweet_berry_bush DamageEvent in age=1 bush:\n{}",
        quiet(&ev1)
    );
    assert_health(
        &a,
        19.0,
        "moving through sweet_berry_bush[age=1] deals 1.0 damage",
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/LivingEntity.java:424-425` (`baseTick`: `if (this.isInWall())
/// this.hurtServer(level, this.damageSources().inWall(), 1.0F)`) and
/// `world/entity/Entity.java:2450-2462` (`isInWall` checks eye AABB at `y + 1.62`
/// against `state.isSuffocating`). The player stands at `A_POS` `[0.5, 64.0, 0.5]`
/// (eyes 65.62, inside block `[0, 65, 0]`); a stone placed overhead suffocates
/// without a walk-in that `movecheck` would position-correct. `bypasses_cooldown`
/// is empty, so the 20-tick hurt window makes exactly ONE hit land.
/// EXPECT: exactly one `minecraft:in_wall` `DamageEvent` and `1.0` damage
/// (`20.0 -> 19.0`).
/// DETECTS: missing suffocation check, checking feet instead of eyes, wrong
/// damage type, or the cooldown window not limiting repeated hits.
#[tokio::test(start_paused = true)]
async fn in_wall_suffocation_deals_one_damage_inside_stone() {
    let (s, a) = solo_survival("StoneSuffocate", &[]).await;
    let mark = a.mark();
    s.fixture_block([0, 65, 0], "stone", &[]).await;
    s.tick(4).await;

    let ev = a.events_since(mark);
    let hits = matching_damage_ticks(&a, &ev, a.entity(), "minecraft:in_wall");
    assert_eq!(
        hits.len(),
        1,
        "exactly one minecraft:in_wall hit (empty bypasses_cooldown -> hurt window):\n{}",
        quiet(&ev)
    );
    assert_health(&a, 19.0, "first in_wall suffocation hit deals 1.0 damage");
    a.assert_healthy();
}

/// VANILLA: `world/level/block/Blocks.java:273` (`GLASS` specifies
/// `.isSuffocating(Blocks::never)`); `Entity.isInWall` (`Entity.java:2459`) skips
/// blocks where `state.isSuffocating` is false.
/// EXPECT: standing with eyes inside `glass` (`[3, 65, 0]`) for 25 ticks causes zero
///   damage (`health == 20.0`) and zero `DamageEvent`.
/// DETECTS: suffocating players inside non-suffocating transparent blocks such as glass.
#[tokio::test(start_paused = true)]
async fn in_wall_glass_does_not_suffocate() {
    let (s, a) = solo_survival("GlassHead", &[]).await;
    s.fixture_block([3, 65, 0], "glass", &[]).await;
    s.tick(1).await;

    let mark = a.mark();
    step(&s, &a, [3.5, 64.0, 0.5], true).await;
    s.tick(25).await;

    let ev = a.events_since(mark);
    assert_health(&a, 20.0, "glass must not suffocate");
    assert!(
        damage_events(&ev, a.entity()).is_empty(),
        "glass must emit no DamageEvent:\n{}",
        quiet(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/level/block/MagmaBlock.java:17-20` (`stepOn`:
/// `if (!entity.isSteppingCarefully() && entity instanceof LivingEntity)
/// entity.hurt(level.damageSources().hotFloor(), 1.0F)`).
/// EXPECT: standing upright (`shift == false`) on `magma_block` emits `DamageEvent`
///   with exact synced `minecraft:hot_floor` ID and reduces health from `20.0` to `19.0`.
/// DETECTS: missing magma block `stepOn` damage, wrong damage amount, or wrong damage type.
#[tokio::test(start_paused = true)]
async fn hot_floor_magma_block_hurts_standing_player() {
    let (s, a) = solo_survival("MagmaWalker", &[]).await;
    s.fixture_block([2, 63, 0], "magma_block", &[]).await;
    s.tick(1).await;

    let mark = a.mark();
    step(&s, &a, [2.5, 64.0, 0.5], true).await;
    step(&s, &a, [2.6, 64.0, 0.5], true).await;
    s.tick(3).await;

    let ev = a.events_since(mark);
    let hits = matching_damage_ticks(&a, &ev, a.entity(), "minecraft:hot_floor");
    assert!(
        !hits.is_empty(),
        "expected minecraft:hot_floor DamageEvent on magma_block:\n{}",
        quiet(&ev)
    );
    assert_health(
        &a,
        19.0,
        "standing on magma_block deals 1.0 hot_floor damage",
    );
    a.assert_healthy();
}

/// VANILLA: `world/level/block/MagmaBlock.java:18` checks `!entity.isSteppingCarefully()`;
/// `world/entity/Entity.java:2966` returns `this.isShiftKeyDown()`;
/// `server/network/ServerGamePacketListenerImpl.java:440` sets `shiftKeyDown` from
/// `ServerboundPlayerInputPacket` bit 5 (`32`).
/// EXPECT: holding shift (`out::player_input(32)`) while standing and walking on
///   `magma_block` for 25 ticks deals zero damage (`health == 20.0`) and emits no `DamageEvent`.
/// DETECTS: magma damage ignoring sneaking / `isSteppingCarefully`.
#[tokio::test(start_paused = true)]
async fn hot_floor_magma_block_zero_damage_when_sneaking() {
    let (s, a) = solo_survival("SneakMagma", &[]).await;
    s.fixture_block([2, 63, 0], "magma_block", &[]).await;
    s.tick(1).await;

    a.send(out::player_input(32)); // shift = true
    s.tick(1).await;

    let mark = a.mark();
    step(&s, &a, [2.5, 64.0, 0.5], true).await;
    step(&s, &a, [2.6, 64.0, 0.5], true).await;
    s.tick(25).await;

    let ev = a.events_since(mark);
    assert_health(&a, 20.0, "sneaking on magma_block must deal 0 damage");
    assert!(
        damage_events(&ev, a.entity()).is_empty(),
        "sneaking on magma_block must emit no DamageEvent:\n{}",
        quiet(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/level/block/PowderSnowBlock.java:82` applies `InsideBlockEffectType.FREEZE`;
/// `world/entity/InsideBlockEffectType.java:8-13` increments `DATA_TICKS_FROZEN` (index `7`,
/// `Entity.java:271`) up to `getTicksRequiredToFreeze() = 140` (`Entity.java:3112`);
/// `LivingEntity.aiStep` (`LivingEntity.java:3341-3343`) deals `1.0F` `freeze` damage
/// whenever `tickCount % 40 == 0 && isFullyFrozen() && canFreeze()`.
/// EXPECT: standing inside `powder_snow` for 225 ticks raises `DATA_TICKS_FROZEN` (index 7)
///   to `140` and deals at least two `minecraft:freeze` hits spaced `40` ticks apart,
///   each reducing health by `1.0`.
/// DETECTS: missing powder snow freezing, wrong 140-tick cap, wrong 40-tick damage cadence,
///   or wrong damage type.
#[tokio::test(start_paused = true)]
async fn powder_snow_freezes_to_140_ticks_and_damages_every_40_ticks() {
    let (s, a) = solo_survival("Frostbite", &[]).await;
    s.fixture_block([3, 64, 0], "powder_snow", &[]).await;
    s.fixture_block([3, 65, 0], "powder_snow", &[]).await;
    s.tick(1).await;

    let mark = a.mark();
    step(&s, &a, [3.5, 64.0, 0.5], true).await;
    for _ in 0..225 {
        step(&s, &a, [3.5, 64.0, 0.5], true).await;
    }

    let ev = a.events_since(mark);
    let frozen_vals = ticks_frozen_in(&ev, a.entity());
    let max_frozen = frozen_vals.iter().copied().max().unwrap_or(0);
    assert_eq!(
        max_frozen,
        140,
        "DATA_TICKS_FROZEN (index 7) must cap at 140 in powder_snow, saw {frozen_vals:?}:\n{}",
        quiet(&ev)
    );

    let freeze_ticks = matching_damage_ticks(&a, &ev, a.entity(), "minecraft:freeze");
    assert!(
        freeze_ticks.len() >= 2,
        "expected >= 2 minecraft:freeze hits after 225 ticks in powder_snow, got {freeze_ticks:?}:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        freeze_ticks[1] - freeze_ticks[0],
        40,
        "freeze damage must fire every 40 ticks (LivingEntity.java:3341), got {freeze_ticks:?}"
    );
    let expected_hp = 20.0 - freeze_ticks.len() as f32;
    assert_health(&a, expected_hp, "each freeze hit deals 1.0 damage");
    a.assert_healthy();
}

/// VANILLA: `world/entity/LivingEntity.java:4269-4287` (`canFreeze` returns `false` if
/// any armor slot matches `#minecraft:freeze_immune_wearables`);
/// `data/minecraft/tags/item/freeze_immune_wearables.json` contains `leather_helmet`,
/// `leather_chestplate`, `leather_leggings`, `leather_boots`.
/// EXPECT: wearing a single `leather_helmet` inside `powder_snow` for 185 ticks keeps
///   `DATA_TICKS_FROZEN == 0`, health at `20.0`, and emits zero `minecraft:freeze` events.
/// DETECTS: requiring a full leather set instead of any single piece, or ignoring
///   `FREEZE_IMMUNE_WEARABLES`.
#[tokio::test(start_paused = true)]
async fn single_leather_armor_piece_prevents_powder_snow_freezing() {
    let (s, a) = solo_survival("WarmHead", &[(HEAD, "leather_helmet", 1)]).await;
    s.fixture_block([3, 64, 0], "powder_snow", &[]).await;
    s.fixture_block([3, 65, 0], "powder_snow", &[]).await;
    s.tick(1).await;

    let mark = a.mark();
    for _ in 0..185 {
        step(&s, &a, [3.5, 64.0, 0.5], true).await;
    }

    let ev = a.events_since(mark);
    let max_frozen = ticks_frozen_in(&ev, a.entity())
        .into_iter()
        .max()
        .unwrap_or(0);
    assert_eq!(
        max_frozen, 0,
        "wearing leather_helmet must prevent DATA_TICKS_FROZEN from rising, got {max_frozen}"
    );
    assert_health(
        &a,
        20.0,
        "leather_helmet must prevent powder snow freeze damage",
    );
    assert!(
        matching_damage_ticks(&a, &ev, a.entity(), "minecraft:freeze").is_empty(),
        "expected no minecraft:freeze DamageEvent with leather_helmet:\n{}",
        quiet(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/Entity.java:630-634` (`y < minY - 64`, overworld `-128`);
/// `world/entity/LivingEntity.java:2318-2319` (`onBelowWorld`: `hurt(fellOutOfWorld(), 4.0F)`);
/// `LivingEntity.hurtServer` (`invulnerableTime > 10` -> hits every 10 ticks);
/// `data/minecraft/tags/damage_type/{bypasses_armor,bypasses_invulnerability}.json`
/// both include `minecraft:out_of_world`.
/// EXPECT: a creative player wearing full diamond armor at `y = -130` takes `4.0`
///   `minecraft:out_of_world` damage every `10` ticks (`5` hits total) and dies
///   (`health == 0.0`, `PlayerCombatKill`).
/// DETECTS: creative invulnerability or armor blocking void damage, wrong 4.0 amount,
///   or wrong 10-tick cadence.
#[tokio::test(start_paused = true)]
async fn out_of_world_deals_4_every_10_ticks_and_kills_creative_armored_player() {
    let s = Server::start(Spec::void()).await;
    let a = s.join("VoidCreative").await;
    s.fixture_inventory(&a, &full_diamond_armor()).await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    s.fixture_game_mode(&a, 1).await;
    s.tick(2).await;

    step(&s, &a, [8.5, 64.0, 0.5], false).await;
    let mut y = 64.0f64;
    while y > -127.0 {
        y = (y - 4.0).max(-127.0);
        step(&s, &a, [8.5, y, 0.5], false).await;
    }
    assert_health(&a, 20.0, "y = -127 is still above min_y - 64 (-128)");

    let mark = a.mark();
    step(&s, &a, [8.5, -130.0, 0.5], false).await;
    s.until(&a, 80, "void kills creative armored player", |st| {
        st.health.is_some_and(|(h, ..)| h <= 0.0)
    })
    .await;
    s.tick(2).await;

    let ev = a.events_since(mark);
    let hits = matching_damage_ticks(&a, &ev, a.entity(), "minecraft:out_of_world");
    assert_eq!(
        hits.len(),
        5,
        "20.0 HP / 4.0 out_of_world damage = exactly 5 hits, got {hits:?}:\n{}",
        quiet(&ev)
    );
    for w in hits.windows(2) {
        assert_eq!(
            w[1] - w[0],
            10,
            "out_of_world hits must be spaced by 10 ticks (invulnerableTime=20, threshold >10), got {hits:?}"
        );
    }
    assert_health(&a, 0.0, "creative armored player must die in void");
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::PlayerCombatKill { .. })),
        "expected PlayerCombatKill on void death:\n{}",
        quiet(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/item/alchemy/Potions.java:38-39` (`HARMING` amp 0, `STRONG_HARMING` amp 1);
/// `world/entity/projectile/throwableitemprojectile/ThrownSplashPotion.java:62-70`;
/// `world/effect/HealOrHarmMobEffect.java:37-41` (`(int)(scale * (6 << amp) + 0.5)`,
/// `damageSources().indirectMagic(source, owner)` -> `minecraft:indirect_magic` in
/// `#minecraft:bypasses_armor`).
/// EXPECT: throwing `splash_potion` of `harming` straight down onto oneself while wearing
///   full diamond armor deals `6.0` (`20.0 -> 14.0`), and `strong_harming` deals `12.0`
///   (`20.0 -> 8.0`), both emitting `minecraft:indirect_magic` `DamageEvent`.
/// DETECTS: diamond armor reducing splash harming damage, wrong 6/12 amounts, or wrong
///   damage type.
#[tokio::test(start_paused = true)]
async fn splash_potion_harming_and_strong_harming_deal_6_and_12_bypassing_armor() {
    let (s, a) = solo_survival("SplashHarm", &full_diamond_armor()).await;

    // Harming I (amp 0 -> 6.0).
    apply_creative_slot(
        &s,
        &a,
        creative_slot_potion(HOTBAR0 as i16, "splash_potion", "harming"),
    )
    .await;
    let m1 = a.mark();
    a.send_all(vec![
        out::move_pos_rot(A_POS, YAW_POS_X, 90.0, true),
        out::use_item(0, 1, YAW_POS_X, 90.0),
        out::client_tick_end(),
    ]);
    s.tick(10).await;
    let ev1 = a.events_since(m1);
    assert!(
        !matching_damage_ticks(&a, &ev1, a.entity(), "minecraft:indirect_magic").is_empty(),
        "splash_potion of harming must emit minecraft:indirect_magic:\n{}",
        quiet(&ev1)
    );
    assert_health(
        &a,
        14.0,
        "splash harming I must deal 6.0 bypassing full diamond armor",
    );

    // Strong Harming II (amp 1 -> 12.0).
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    s.tick(20).await;
    apply_creative_slot(
        &s,
        &a,
        creative_slot_potion(HOTBAR0 as i16, "splash_potion", "strong_harming"),
    )
    .await;
    let m2 = a.mark();
    a.send_all(vec![
        out::move_pos_rot(A_POS, YAW_POS_X, 90.0, true),
        out::use_item(0, 2, YAW_POS_X, 90.0),
        out::client_tick_end(),
    ]);
    s.tick(10).await;
    let ev2 = a.events_since(m2);
    assert!(
        !matching_damage_ticks(&a, &ev2, a.entity(), "minecraft:indirect_magic").is_empty(),
        "splash_potion of strong_harming must emit minecraft:indirect_magic:\n{}",
        quiet(&ev2)
    );
    assert_health(
        &a,
        8.0,
        "splash strong_harming II must deal 12.0 bypassing full diamond armor",
    );
    a.assert_healthy();
}

/// VANILLA: `world/effect/HealOrHarmMobEffect.java:18-24` (`applyEffectTick` calls
/// `mob.hurtServer(level, mob.damageSources().magic(), (float)(6 << amp))`);
/// `data/minecraft/tags/damage_type/bypasses_armor.json` includes `minecraft:magic`.
/// EXPECT: drinking a `potion` of `harming` (32 ticks use duration) while wearing full
///   diamond armor emits `minecraft:magic` `DamageEvent` and deals exact `6.0` damage
///   (`20.0 -> 14.0`).
/// DETECTS: drinkable harming potion reduced by armor or emitting wrong damage type.
#[tokio::test(start_paused = true)]
async fn drinking_harming_potion_deals_6_magic_damage_bypassing_armor() {
    let (s, a) = solo_survival("DrinkHarm", &full_diamond_armor()).await;
    apply_creative_slot(
        &s,
        &a,
        creative_slot_potion(HOTBAR0 as i16, "potion", "harming"),
    )
    .await;

    let mark = a.mark();
    a.send(out::use_item(0, 1, YAW_POS_X, 0.0));
    s.tick(35).await;

    let ev = a.events_since(mark);
    assert!(
        !matching_damage_ticks(&a, &ev, a.entity(), "minecraft:magic").is_empty(),
        "drinking harming potion must emit minecraft:magic:\n{}",
        quiet(&ev)
    );
    assert_health(
        &a,
        14.0,
        "drinking harming potion deals 6.0 magic damage bypassing diamond armor",
    );
    a.assert_healthy();
}

/// VANILLA: `world/level/block/TntBlock.java:48,57` (flint-and-steel priming gives the
/// `PrimedTnt` an owner), `PrimedTnt.java:39,41,135` (80t fuse, radius `4.0F`),
/// `ServerExplosion.java:184-195` + `ExplosionDamageCalculator.java:27-33`:
/// `pow = (1 − dist/(2r)) · exposure`, damage `((pow² + pow)/2) · 7 · 2r + 1`.
/// Owned TNT (`Explosion.getIndirectSourceEntity` = the player) uses
/// `DamageSources.explosion(player, tnt)` → `minecraft:player_explosion`.
/// SmolMC LIMITS (`replication/entities.rs:4422-4426`): exposure is fixed at 1.0 —
/// no `getSeenPercent` ray-cast — so wall geometry cannot lower the blast; instead
/// the boundary is pinned: a player at exactly `2r = 8.0` has `pow = 0` and takes
/// only the `+1.0` floor term. The TNT entity centre is the block centre with the
/// `PrimedTnt` bounding-box offset: feet + `0.98 · 0.0625 = 0.06125` in y.
/// EXPECT:
///   (a) proximity scaling: the 5.0-block player (~15.43 dmg) takes strictly more
///       `minecraft:player_explosion` damage than the 7.0-block player (~4.94), both > 0;
///   (b) boundary: the player at exactly `dist == 8.0 == 2r` takes exactly `1.0`
///       (`20.0 -> 19.0`), strictly less than the open 5.0-block reference (~15.43).
///       The 3x3 `obsidian` wall at x = 2 is occlusion narrative only (exposure is
///       production-fixed at 1.0; obsidian is also explosion-immune).
/// DETECTS: flat distance-independent explosion damage, wrong `player_explosion`
///   damage type, or a wrong boundary floor term.
#[tokio::test(start_paused = true)]
async fn tnt_explosion_scales_with_proximity_and_obsidian_wall_occludes_damage() {
    // Part A: proximity scaling (5.0 vs 7.0 blocks from the TNT, open air).
    let f_dist = fight_with(
        Spec::survival(),
        at(
            [5.5, 64.0, 0.5],
            YAW_NEG_X,
            &[(HOTBAR0, "flint_and_steel", 1)],
        ),
        at([7.5, 64.0, 0.5], YAW_NEG_X, &[]),
        None,
    )
    .await;
    f_dist.s.fixture_block([0, 64, 0], "tnt", &[]).await;
    let ma = f_dist.a.mark();
    let mb = f_dist.b.mark();
    f_dist.a.send(out::use_item_on(
        0,
        [0, 64, 0],
        1,
        [0.5, 0.5, 0.5],
        false,
        1,
    ));
    f_dist.s.tick(85).await;

    let eva = f_dist.a.events_since(ma);
    let evb = f_dist.b.events_since(mb);
    assert!(
        !matching_damage_ticks(
            &f_dist.a,
            &eva,
            f_dist.a.entity(),
            "minecraft:player_explosion"
        )
        .is_empty(),
        "closer player must receive minecraft:player_explosion DamageEvent:\n{}",
        quiet(&eva)
    );
    assert!(
        !matching_damage_ticks(
            &f_dist.b,
            &evb,
            f_dist.b.entity(),
            "minecraft:player_explosion"
        )
        .is_empty(),
        "farther player must receive minecraft:player_explosion DamageEvent:\n{}",
        quiet(&evb)
    );
    let dmg_near = 20.0 - health(&f_dist.a);
    let dmg_far = 20.0 - health(&f_dist.b);
    assert!(
        dmg_near > dmg_far && dmg_far > 0.0,
        "closer player (5.0 blocks, dmg={dmg_near}) must take strictly more TNT damage than farther player (7.0 blocks, dmg={dmg_far})"
    );

    // Part B: the 2r boundary. The primed TNT is a physics entity: it launches
    // with `Motion [0.02, 0.2, 0]` (`sim_spawn_tnt`, chain = false) and drifts
    // ballistically (gravity -0.04/tick, airborne x0.98 / grounded x0.7
    // damping) over the 80-tick fuse, so the blast centre is the deterministic
    // `[0.7059545122566011, 64.06125, 0.5]` (spawn `[0.5, 64, 0.5]` + 80 ticks
    // of drift; centre y = feet + 0.98*0.0625, `PrimedTnt` bounding box). A
    // player at [x, 64, 0.5] is exactly `dist == 8.0 == 2r` when the horizontal
    // leg squares to `64.0 - (0.98*0.0625)^2`:
    // `x = centre_x + sqrt(64.0 - (0.98*0.0625)^2) ~= 8.7057200`. There `pow == 0`
    // and only the +1.0 floor term lands (health 19.0). The 3x3 obsidian wall
    // at x = 2 is occlusion narrative only: exposure is production-fixed at
    // 1.0 (`entities.rs:4425` LIMITS) and obsidian is blast-immune.
    let occluded_x = 0.7059545122566011
        + (64.0 - (f64::from(0.98_f32) * 0.0625) * (f64::from(0.98_f32) * 0.0625)).sqrt();
    let f_wall = fight_with(
        Spec::survival(),
        at(
            [-4.5, 64.0, 0.5],
            YAW_POS_X,
            &[(HOTBAR0, "flint_and_steel", 1)],
        ),
        at([occluded_x, 64.0, 0.5], YAW_NEG_X, &[]),
        None,
    )
    .await;
    for y in 64..=66 {
        for z in -1..=1 {
            f_wall.s.fixture_block([2, y, z], "obsidian", &[]).await;
        }
    }
    f_wall.s.fixture_block([0, 64, 0], "tnt", &[]).await;
    let ma = f_wall.a.mark();
    let mb = f_wall.b.mark();
    f_wall.a.send(out::use_item_on(
        0,
        [0, 64, 0],
        1,
        [0.5, 0.5, 0.5],
        false,
        1,
    ));
    f_wall.s.tick(85).await;

    let eva = f_wall.a.events_since(ma);
    let evb = f_wall.b.events_since(mb);
    assert!(
        !matching_damage_ticks(
            &f_wall.a,
            &eva,
            f_wall.a.entity(),
            "minecraft:player_explosion"
        )
        .is_empty(),
        "open player must receive minecraft:player_explosion DamageEvent:\n{}",
        quiet(&eva)
    );
    assert!(
        !matching_damage_ticks(
            &f_wall.b,
            &evb,
            f_wall.b.entity(),
            "minecraft:player_explosion"
        )
        .is_empty(),
        "boundary player must receive minecraft:player_explosion DamageEvent:\n{}",
        quiet(&evb)
    );
    let dmg_open = 20.0 - health(&f_wall.a);
    let dmg_edge = 20.0 - health(&f_wall.b);
    assert!(
        dmg_open > dmg_edge,
        "open 5.0-block player (dmg={dmg_open}) must take strictly more than the 2r boundary player (dmg={dmg_edge})"
    );
    assert_health(
        &f_wall.b,
        19.0,
        "player at exactly dist == 2r == 8.0 has pow == 0 and takes the +1.0 floor term",
    );
}

// ============================================================================
// 2. 26.3 Combat Weapons & Projectiles
// ============================================================================

/// VANILLA: `world/item/MaceItem.java:31,85-126,210-217` + `Player.java:941-946`:
/// - Base mace `ATTACK_DAMAGE = 1.0 + 5.0 = 6.0`.
/// - When `fallDistance > 1.5 && !isFallFlying()`, `getAttackDamageBonus` returns:
///   - `d <= 3.0`: `4.0 * d`
///   - `3.0 < d <= 8.0`: `12.0 + 2.0 * (d - 3.0)`
///   - `d > 8.0`: `22.0 + (d - 8.0)`
/// - `Player.attack` adds the bonus BEFORE the `1.5F` crit check; sprinting (`!canCriticalAttack`)
///   isolates the exact un-critted smash formula:
///   - `d = 2.0` -> `6 + 8 = 14.0`
///   - `d = 5.0` -> `6 + 16 = 22.0`
///   - `d = 10.0` -> `6 + 24 = 30.0`
/// - `getItemDamageSource` returns `minecraft:mace_smash`; `postHurtEnemy` calls
///   `attacker.resetFallDistance()`, negating fall damage on immediate landing.
/// EXPECT: all three fall-distance tiers produce exact armor-mitigated damage against full
///   diamond armor, emit `minecraft:mace_smash`, and attacker A lands after the 10-block
///   smash taking `0.0` fall damage (`health == 20.0`).
/// DETECTS: wrong mace tier slopes (4/2/1), missing `mace_smash` damage type, or failure to
///   reset attacker's fall distance on smash hit.
#[tokio::test(start_paused = true)]
async fn mace_smash_three_fall_tiers_damage_type_and_fall_reset() {
    let f = duel(Some("mace"), &full_diamond_armor()).await;

    for (fall_dist, expected_raw) in [(2.0f64, 14.0f32), (5.0f64, 22.0f32), (10.0f64, 30.0f32)] {
        f.s.fixture_vitals(&f.a, 20.0, 17, 0.0, 0.0).await;
        f.s.fixture_vitals(&f.b, 20.0, 17, 0.0, 0.0).await;
        f.s.tick(CHARGE).await;

        // Ascend to peak while airborne, then descend `fall_dist` in 1-block steps to y = 65.0.
        let hit_y = 65.0;
        let peak_y = hit_y + fall_dist;
        place(&f.a, [A_POS[0], A_POS[1], A_POS[2]], YAW_POS_X, false);
        f.s.tick(1).await;
        let mut y = A_POS[1];
        while y < peak_y {
            y = (y + 3.0).min(peak_y);
            place(&f.a, [A_POS[0], y, A_POS[2]], YAW_POS_X, false);
            f.s.tick(1).await;
        }
        // Reset fall distance cleanly at peak via descending steps from peak_y to hit_y.
        // Start sprinting so `canCriticalAttack` is false and pure smash formula applies.
        f.a.send(out::player_command(f.a.entity(), out::START_SPRINTING, 0));
        while y > hit_y {
            y = (y - 1.0).max(hit_y);
            place(&f.a, [A_POS[0], y, A_POS[2]], YAW_POS_X, false);
            f.s.tick(1).await;
        }

        let mb = f.b.mark();
        f.a.send(out::attack(f.b.entity()));
        f.s.tick(2).await;

        let evb = f.b.events_since(mb);
        assert!(
            !matching_damage_ticks(&f.b, &evb, f.b.entity(), "minecraft:mace_smash").is_empty(),
            "mace smash at fall={fall_dist} must emit minecraft:mace_smash:\n{}",
            quiet(&evb)
        );
        let want_hp = 20.0 - after_armor(expected_raw, 20.0, 8.0);
        let got_hp = health(&f.b);
        assert!(
            (got_hp - want_hp).abs() < 1e-4,
            "mace smash at fall={fall_dist}: expected raw {expected_raw} -> hp {want_hp}, got {got_hp}"
        );

        // Immediately land on ground after smash: `postHurtEnemy` reset fallDistance -> 0 fall dmg.
        place(&f.a, [A_POS[0], 64.0, A_POS[2]], YAW_POS_X, true);
        f.a.send(out::player_command(f.a.entity(), out::STOP_SPRINTING, 0));
        f.s.tick(2).await;
        assert_health(
            &f.a,
            20.0,
            &format!("mace smash at fall={fall_dist} must reset attacker fall distance on landing"),
        );
    }

    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `world/item/MaceItem.java:31,97,210-217`:
/// `canSmashAttack` requires `fallDistance > 1.5D`. At `fallDistance == 1.0` (`<= 1.5`),
/// `getAttackDamageBonus` returns `0.0F` and `getItemDamageSource` falls back to
/// `minecraft:player_attack`.
/// EXPECT: hitting B with a `mace` while sprinting after a `1.0`-block fall deals only
///   base `6.0` damage (`20.0 -> 14.0`) with `minecraft:player_attack`, NOT `minecraft:mace_smash`.
/// DETECTS: off-by-one or missing `1.5` fall-distance threshold on mace smash.
#[tokio::test(start_paused = true)]
async fn mace_at_or_below_1_5_fall_distance_gives_no_smash_bonus() {
    let f = duel(Some("mace"), &[]).await;

    place(&f.a, [A_POS[0], 66.0, A_POS[2]], YAW_POS_X, false);
    f.s.tick(1).await;
    f.a.send(out::player_command(f.a.entity(), out::START_SPRINTING, 0));
    place(&f.a, [A_POS[0], 65.0, A_POS[2]], YAW_POS_X, false);
    f.s.tick(1).await;

    let mb = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let evb = f.b.events_since(mb);

    assert_health(
        &f.b,
        14.0,
        "mace at fall=1.0 (<= 1.5) while sprinting deals base 6.0 only",
    );
    assert!(
        matching_damage_ticks(&f.b, &evb, f.b.entity(), "minecraft:mace_smash").is_empty(),
        "fall=1.0 must NOT emit minecraft:mace_smash:\n{}",
        quiet(&evb)
    );
    assert!(
        !matching_damage_ticks(&f.b, &evb, f.b.entity(), "minecraft:player_attack").is_empty(),
        "fall=1.0 mace hit must emit minecraft:player_attack:\n{}",
        quiet(&evb)
    );
    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `server/network/ServerGamePacketListenerImpl.java:1468-1481` (`case STAB`),
/// `world/item/component/PiercingWeapon.java:71-98` (`attack`), `world/item/Item.java:543`
/// (`diamond_spear`: `ATTACK_DAMAGE = 1.0 + 3.0 = 4.0`, `AttackRange(2.0, 4.5, ...)`,
/// `DAMAGE_TYPE = minecraft:spear`, `Weapon(1)`, hit sound `item.spear.hit`).
/// EXPECT: sending `out::player_action(out::STAB, [0; 3], 0, 1)` with a charged
///   `diamond_spear` aimed at B 3.0 blocks away deals exact `4.0` damage (`20.0 -> 16.0`),
///   emits `minecraft:spear` `DamageEvent`, plays `item.spear.hit`, and wears `1` durability.
/// DETECTS: unimplemented `STAB` action, wrong spear damage/reach, missing `minecraft:spear`
///   damage type, or missing weapon durability loss.
#[tokio::test(start_paused = true)]
async fn spear_stab_action_deals_spear_damage_and_wears_durability() {
    let f = fight_with(
        Spec::survival(),
        at(A_POS, YAW_POS_X, &[(HOTBAR0, "diamond_spear", 1)]),
        at([3.5, 64.0, 0.5], YAW_NEG_X, &[]),
        None,
    )
    .await;

    let ma = f.a.mark();
    let mb = f.b.mark();
    f.a.send(out::player_action(out::STAB, [0; 3], 0, 1));
    f.s.tick(2).await;

    let eva = f.a.events_since(ma);
    let evb = f.b.events_since(mb);
    assert_health(
        &f.b,
        16.0,
        "diamond_spear STAB deals 1.0 + 3.0 = 4.0 damage",
    );
    assert!(
        !matching_damage_ticks(&f.b, &evb, f.b.entity(), "minecraft:spear").is_empty(),
        "diamond_spear STAB must emit minecraft:spear DamageEvent:\n{}",
        quiet(&evb)
    );
    assert!(
        has_any_sound(&eva, "item.spear.hit"),
        "diamond_spear STAB hit must play item.spear.hit:\n{}",
        quiet(&eva)
    );
    assert_eq!(
        slot_damage(&f.a, HOTBAR0),
        Some(1),
        "diamond_spear STAB must wear 1 durability: {}",
        slot_show(&f.a, HOTBAR0)
    );
    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `world/item/Item.java:543` (`AttackRange` min reach `2.0F`, `MINIMUM_ATTACK_CHARGE = 1.0F`);
/// `server/network/ServerGamePacketListenerImpl.java:1473` (`cannotAttackWithItem(itemInHand, 5)`).
/// EXPECT:
///   (a) `STAB` against a target inside minimum reach (0.7 blocks away) deals `0` damage.
///   (b) A follow-up `STAB` 2 ticks after a valid stab (before full charge) is rejected and
///       deals `0` damage to a fresh target at 3.0 blocks.
/// DETECTS: missing `AttackRange` min-reach check or missing `MINIMUM_ATTACK_CHARGE` gate on `STAB`.
#[tokio::test(start_paused = true)]
async fn spear_stab_enforces_min_reach_and_minimum_charge() {
    let f = fight_with(
        Spec::survival(),
        at(A_POS, YAW_POS_X, &[(HOTBAR0, "diamond_spear", 1)]),
        at([1.2, 64.0, 0.5], YAW_NEG_X, &[]),
        Some(at([0.5, 64.0, 3.5], 180.0, &[])),
    )
    .await;

    // Part A: B is at distance 0.7 (< 2.0 min reach) -> STAB must not hit B.
    f.a.send(out::player_action(out::STAB, [0; 3], 0, 1));
    f.s.tick(2).await;
    assert_health(
        &f.b,
        20.0,
        "target inside spear 2.0-block min reach must take 0 damage",
    );

    // Part B: 2 ticks after STAB (attackStrengthScale < 1.0), turn to C at 3.0 blocks -> rejected.
    f.a.send_all(vec![
        out::move_rot(YAW_POS_Z, 0.0, true),
        out::player_action(out::STAB, [0; 3], 0, 2),
    ]);
    f.s.tick(2).await;
    assert_health(
        f.c(),
        20.0,
        "uncharged follow-up STAB must be rejected by MINIMUM_ATTACK_CHARGE",
    );

    f.a.assert_healthy();
    f.b.assert_healthy();
    f.c().assert_healthy();
}

/// VANILLA: `world/item/WindChargeItem.java:29-42` (`use` spawns `wind_charge`, consumes 1,
/// plays `entity.wind_charge.throw`); `WindCharge.java:26,58-60` (radius `1.2F`,
/// `damagesEntities = false`, `knockbackMultiplier = 1.22F`); `ServerPlayer.java:1490-1495`
/// (`onExplosionHit` sets `ignoreFallDamageFromCurrentImpulse = true` for `WIND_CHARGE`).
/// EXPECT: using `wind_charge` aimed straight down (`pitch = 90.0`) consumes 1 item, spawns a
///   `wind_charge` entity, emits `Cb::Explode` with positive upward `knockback` (`y > 0`),
///   and deals `0.0` explosion damage (`health == 20.0`).
/// DETECTS: missing `wind_charge` projectile/explosion, missing upward impulse, or
///   wind charge explosion dealing damage to the thrower.
#[tokio::test(start_paused = true)]
async fn wind_charge_launches_applies_upward_knockback_without_explosion_damage() {
    let (s, a) = solo_survival("WindJumper", &[(HOTBAR0, "wind_charge", 4)]).await;
    let wc_kind = vanilla::entity_type("wind_charge");

    let mark = a.mark();
    a.send_all(vec![
        out::move_pos_rot(A_POS, YAW_POS_X, 90.0, true),
        out::use_item(0, 1, YAW_POS_X, 90.0),
        out::client_tick_end(),
    ]);
    s.tick(6).await;

    let ev = a.events_since(mark);
    assert_eq!(
        a.st().inventory[HOTBAR0].count,
        3,
        "using wind_charge must consume 1 item"
    );
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == wc_kind)),
        "using wind_charge must spawn wind_charge entity:\n{}",
        quiet(&ev)
    );
    let upward_kb = ev.iter().any(|e| match e.pkt {
        Cb::Explode {
            knockback: Some(kb),
            ..
        } => kb[1] > 0.1,
        _ => false,
    });
    assert!(
        upward_kb,
        "wind_charge burst below feet must deliver upward Explode knockback:\n{}",
        quiet(&ev)
    );
    assert_health(&a, 20.0, "wind_charge burst must deal 0 explosion damage");
    a.assert_healthy();
}

/// VANILLA: `world/entity/projectile/hurtingprojectile/windcharge/WindCharge.java:59`
/// (`Level.ExplosionInteraction.TRIGGER`), `ServerExplosion.java:338-340`
/// (`canTriggerBlocks() == true`), and `onExplosionHit` in `LeverBlock.java:78-83`,
/// `ButtonBlock.java:81-86`, `DoorBlock.java:78-83`, `TrapDoorBlock.java:93-98`.
/// EXPECT: throwing a `wind_charge` at the center of a cluster containing an unpowered
///   `lever`, an unpowered `oak_button`, a closed `oak_door`, and a closed `oak_trapdoor`
///   within radius 1.2 toggles all four redstone/openable blocks without destroying them.
/// DETECTS: wind charge failing to trigger interactive blocks or destroying them like TNT.
#[tokio::test(start_paused = true)]
async fn wind_charge_triggers_lever_button_door_and_trapdoor() {
    let (s, a) = solo_survival("WindRedstone", &[(HOTBAR0, "wind_charge", 4)]).await;

    // Stone target at [3, 64, 0]; interactive blocks adjacent within 1.2-block burst radius.
    s.fixture_block([3, 64, 0], "stone", &[]).await;
    s.fixture_block(
        [3, 65, 0],
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.fixture_block(
        [2, 64, 0],
        "oak_button",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.fixture_block(
        [3, 64, 1],
        "oak_trapdoor",
        &[("facing", "north"), ("half", "bottom"), ("open", "false")],
    )
    .await;
    s.fixture_block(
        [3, 64, -1],
        "oak_door",
        &[
            ("facing", "north"),
            ("half", "lower"),
            ("hinge", "left"),
            ("open", "false"),
        ],
    )
    .await;
    s.fixture_block(
        [3, 65, -1],
        "oak_door",
        &[
            ("facing", "north"),
            ("half", "upper"),
            ("hinge", "left"),
            ("open", "false"),
        ],
    )
    .await;
    s.tick(2).await;

    // Aim directly at [3, 64.5, 0.5] from [0.5, 64.0, 0.5] (eye y = 65.62, dx = 2.5, dy = -1.12 -> pitch ~24 deg).
    a.send_all(vec![
        out::move_pos_rot(A_POS, YAW_POS_X, 24.0, true),
        out::use_item(0, 1, YAW_POS_X, 24.0),
        out::client_tick_end(),
    ]);
    s.tick(8).await;

    let lever = a.st().block([3, 65, 0]).expect("lever block state");
    let button = a.st().block([2, 64, 0]).expect("button block state");
    let trapdoor = a.st().block([3, 64, 1]).expect("trapdoor block state");
    let door = a.st().block([3, 64, -1]).expect("door block state");

    assert!(
        vanilla::describe_state(lever).contains("powered=true"),
        "wind_charge must flip lever to powered=true, got {}",
        vanilla::describe_state(lever)
    );
    assert!(
        vanilla::describe_state(button).contains("powered=true"),
        "wind_charge must press oak_button to powered=true, got {}",
        vanilla::describe_state(button)
    );
    assert!(
        vanilla::describe_state(trapdoor).contains("open=true"),
        "wind_charge must toggle oak_trapdoor to open=true, got {}",
        vanilla::describe_state(trapdoor)
    );
    assert!(
        vanilla::describe_state(door).contains("open=true"),
        "wind_charge must toggle oak_door to open=true, got {}",
        vanilla::describe_state(door)
    );
    a.assert_healthy();
}

/// VANILLA: `world/item/CrossbowItem.java:39,65-108,202-244`:
/// `getChargeDuration` = `Mth.floor(1.25F * 20.0F) = 25` ticks; releasing before 25 ticks
/// does NOT load an arrow; holding for >= 25 ticks consumes 1 arrow, writes
/// `DataComponents.CHARGED_PROJECTILES`, plays `item.crossbow.loading_end`, and a subsequent
/// single `use_item` fires an `arrow` entity immediately with `item.crossbow.shoot`.
/// EXPECT:
///   (a) Releasing at 10 ticks consumes 0 arrows and spawns no arrow on next use.
///   (b) Charging for 26 ticks and releasing consumes 1 arrow and plays `item.crossbow.loading_end`.
///   (c) Sending a single `use_item` immediately spawns an `arrow` entity and plays
///       `item.crossbow.shoot`.
/// DETECTS: crossbow firing on release like a bow, wrong 25-tick charge duration, or
///   failure to persist loaded projectile for immediate firing on second use.
#[tokio::test(start_paused = true)]
async fn crossbow_25_tick_charge_loads_projectile_and_second_use_fires_immediately() {
    let (s, a) = solo_survival("Crossbowman", &[(HOTBAR0, "crossbow", 1), (9, "arrow", 2)]).await;
    let arrow_kind = vanilla::entity_type("arrow");

    // Part A: early release at 10 ticks (< 25) must NOT charge the crossbow.
    let m_early = a.mark();
    a.send(out::use_item(0, 1, YAW_POS_X, 0.0));
    s.tick(10).await;
    a.send(out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2));
    s.tick(2).await;
    let ev_early = a.events_since(m_early);
    assert_eq!(
        a.st().inventory[9].count,
        2,
        "10-tick partial crossbow draw must not consume an arrow"
    );
    assert!(
        !ev_early
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == arrow_kind)),
        "releasing crossbow at 10 ticks must not spawn an arrow:\n{}",
        quiet(&ev_early)
    );

    // Part B: full 25+ tick charge loads 1 arrow without firing yet.
    let m_load = a.mark();
    a.send(out::use_item(0, 3, YAW_POS_X, 0.0));
    s.tick(26).await;
    a.send(out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 4));
    s.tick(2).await;
    let ev_load = a.events_since(m_load);
    assert_eq!(
        a.st().inventory[9].count,
        1,
        "25-tick crossbow charge must consume 1 arrow"
    );
    assert!(
        has_any_sound(&ev_load, "item.crossbow.loading_end"),
        "expected item.crossbow.loading_end sound:\n{}",
        quiet(&ev_load)
    );
    assert!(
        !ev_load
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == arrow_kind)),
        "charging and releasing crossbow must not fire yet:\n{}",
        quiet(&ev_load)
    );

    // Part C: second use_item fires the loaded arrow immediately.
    let m_fire = a.mark();
    a.send(out::use_item(0, 5, YAW_POS_X, 0.0));
    s.tick(3).await;
    let ev_fire = a.events_since(m_fire);
    assert!(
        ev_fire
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == arrow_kind)),
        "second use_item on loaded crossbow must immediately spawn arrow:\n{}",
        quiet(&ev_fire)
    );
    assert!(
        has_any_sound(&ev_fire, "item.crossbow.shoot"),
        "firing loaded crossbow must play item.crossbow.shoot:\n{}",
        quiet(&ev_fire)
    );
    a.assert_healthy();
}

/// VANILLA: `world/item/TridentItem.java:34-36,61-93` (`THROW_THRESHOLD_TIME = 10`;
/// releasing at `< 10` ticks does nothing; releasing at `>= 10` ticks consumes the trident
/// from hand and spawns `ThrownTrident`); `ThrownTrident.java:133-146` (`dmg = 8.0F`,
/// `damageSources().trident` -> `minecraft:trident`).
/// EXPECT:
///   (a) Releasing `trident` after 5 ticks does NOT spawn a `trident` entity and keeps it in hand.
///   (b) Releasing `trident` after 12 ticks aimed at B spawns a `trident` entity, empties A's
///       hand, hits B with `minecraft:trident` `DamageEvent`, and reduces B's health from `20.0`
///       to `12.0` (`8.0` damage).
/// DETECTS: missing 10-tick throw threshold, missing `trident` projectile entity, wrong
///   8.0 thrown damage, or wrong damage type.
#[tokio::test(start_paused = true)]
async fn trident_throw_requires_10_ticks_and_deals_8_trident_damage() {
    let f = fight_with(
        Spec::survival(),
        at(A_POS, YAW_POS_X, &[(HOTBAR0, "trident", 1)]),
        at([3.5, 64.0, 0.5], YAW_NEG_X, &[]),
        None,
    )
    .await;
    let trident_kind = vanilla::entity_type("trident");

    // Part A: 5 ticks (< 10) must not throw.
    let m_short = f.a.mark();
    f.a.send(out::use_item(0, 1, YAW_POS_X, 0.0));
    f.s.tick(5).await;
    f.a.send(out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2));
    f.s.tick(2).await;
    let ev_short = f.a.events_since(m_short);
    assert!(
        !ev_short
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == trident_kind)),
        "releasing trident after 5 ticks (< 10) must not throw:\n{}",
        quiet(&ev_short)
    );
    assert_eq!(
        f.a.st().inventory[HOTBAR0].name(),
        "trident",
        "trident must stay in hand after 5-tick release"
    );

    // Part B: 12 ticks (>= 10) throws trident at B and deals 8.0 damage.
    let ma = f.a.mark();
    let mb = f.b.mark();
    f.a.send(out::use_item(0, 3, YAW_POS_X, 0.0));
    f.s.tick(12).await;
    f.a.send(out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 4));
    f.s.tick(10).await;

    let eva = f.a.events_since(ma);
    let evb = f.b.events_since(mb);
    assert!(
        eva.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == trident_kind)),
        "releasing trident after 12 ticks must spawn trident entity:\n{}",
        quiet(&eva)
    );
    assert!(
        f.a.st().inventory[HOTBAR0].is_empty(),
        "thrown trident must leave mainhand"
    );
    assert!(
        !matching_damage_ticks(&f.b, &evb, f.b.entity(), "minecraft:trident").is_empty(),
        "thrown trident hit must emit minecraft:trident DamageEvent:\n{}",
        quiet(&evb)
    );
    assert_health(
        &f.b,
        12.0,
        "thrown trident deals exact 8.0 damage (20.0 - 8.0)",
    );
    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `world/entity/LivingEntity.java:1510-1547` (`checkTotemDeathProtection` checks
/// `InteractionHand.MAIN_HAND` then `OFF_HAND`); `world/item/component/DeathProtection.java:24`
/// (`TOTEM_OF_UNDYING`: sets health to `1.0F`, clears effects, applies Regeneration II 900t,
/// Absorption II 100t, Fire Resistance I 800t); `EntityEvent.PROTECTED_FROM_DEATH = 35`.
/// EXPECT: B at `3.0` HP holding `totem_of_undying` in `OFFHAND` survives a lethal
///   `diamond_sword` hit with `EntityEvent(35)`, health `1.0` (or `2.0` after 1 Regen II tick),
///   Regeneration II (900t), Absorption II (100t), Fire Resistance I (800t), and empty offhand.
/// DETECTS: offhand totem ignored on melee fatality or wrong granted effect durations/amplifiers.
#[tokio::test(start_paused = true)]
async fn totem_in_offhand_pops_on_fatal_melee_with_exact_effects() {
    let f = duel(Some("diamond_sword"), &[(OFFHAND, "totem_of_undying", 1)]).await;
    f.s.fixture_vitals(&f.b, 3.0, 17, 0.0, 0.0).await;
    f.s.tick(2).await;

    let mb = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let evb = f.b.events_since(mb);

    assert!(
        f.b.st().inventory[OFFHAND].is_empty(),
        "offhand totem must be consumed"
    );
    assert!(
        !evb.iter()
            .any(|e| matches!(e.pkt, Cb::PlayerCombatKill { .. })),
        "offhand totem must prevent death:\n{}",
        quiet(&evb)
    );
    assert!(
        entity_events(&evb, f.b.entity()).contains(&35),
        "expected EntityEvent(35) on totem pop:\n{}",
        quiet(&evb)
    );
    let hp = health(&f.b);
    assert!(
        hp == 1.0 || hp == 2.0,
        "totem sets health to 1.0F (+1 if Regen II ticked), got {hp}"
    );

    let effs = f.b.st().effects.clone();
    assert_eq!(
        effs.get(&vanilla::mob_effect("regeneration"))
            .map(|&(a, d, _)| (a, d)),
        Some((1, 900))
    );
    assert_eq!(
        effs.get(&vanilla::mob_effect("absorption"))
            .map(|&(a, d, _)| (a, d)),
        Some((1, 100))
    );
    assert_eq!(
        effs.get(&vanilla::mob_effect("fire_resistance"))
            .map(|&(a, d, _)| (a, d)),
        Some((0, 800))
    );
    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `world/entity/LivingEntity.java:1516-1522` loops `for (InteractionHand hand :
/// InteractionHand.values())` (`MAIN_HAND` before `OFF_HAND`) and breaks after consuming one.
/// EXPECT: when B holds `totem_of_undying` in BOTH mainhand (`HOTBAR0`) and `OFFHAND`, a single
///   lethal hit consumes ONLY mainhand and leaves the offhand totem intact.
/// DETECTS: consuming both totems at once or preferring offhand over mainhand.
#[tokio::test(start_paused = true)]
async fn totem_prefers_mainhand_over_offhand_when_holding_two() {
    let f = duel(
        Some("diamond_sword"),
        &[
            (HOTBAR0, "totem_of_undying", 1),
            (OFFHAND, "totem_of_undying", 1),
        ],
    )
    .await;
    f.s.fixture_vitals(&f.b, 3.0, 17, 0.0, 0.0).await;
    f.s.tick(2).await;

    let mb = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let evb = f.b.events_since(mb);

    assert!(
        entity_events(&evb, f.b.entity()).contains(&35),
        "expected EntityEvent(35)"
    );
    assert!(
        f.b.st().inventory[HOTBAR0].is_empty(),
        "mainhand totem must be consumed first"
    );
    assert_eq!(
        f.b.st().inventory[OFFHAND].name(),
        "totem_of_undying",
        "offhand totem must remain untouched when mainhand totem pops"
    );
    f.a.assert_healthy();
    f.b.assert_healthy();
}

// ============================================================================
// 3. Enchantment Behavioral Combat Effects (via `enchantments` DataComponent)
// ============================================================================

/// VANILLA: `data/minecraft/enchantment/smite.json` adds `linear(2.5, 2.5)` (`+12.5` at level V)
/// ONLY when target matches `#minecraft:sensitive_to_smite` (includes `zombie`, NOT `player`);
/// `world/entity/monster/zombie/Zombie.java:136` gives `zombie` `2.0` base armor (`0.0` toughness).
/// EXPECT: a `wooden_sword` (`4.0` base) with `smite: 5` deals exact `4.0` to player B
///   (`20.0 -> 16.0`), and deals `after_armor(16.5, 2.0, 0.0)` to a `zombie` (remaining HP
///   `20.0 - after_armor(16.5, 2.0, 0.0) ≈ 3.764`, far below unenchanted `16.064`).
/// DETECTS: Smite ignored, Smite applying to non-undead players, or wrong +2.5/level slope.
#[tokio::test(start_paused = true)]
async fn smite_v_adds_12_5_against_zombie_only() {
    let f = duel(None, &[]).await;
    apply_creative_slot(
        &f.s,
        &f.a,
        creative_slot_enchanted(&f.a, HOTBAR0 as i16, "wooden_sword", &[("smite", 5)]),
    )
    .await;
    f.s.tick(CHARGE).await;

    // Against player B: Smite V must add 0.0 -> wooden_sword base 4.0 only.
    f.a_hits(f.b.entity()).await;
    assert_health(
        &f.b,
        16.0,
        "wooden_sword + Smite V vs player deals base 4.0 only",
    );

    // Against zombie (20 HP, 2.0 armor): 4.0 + 12.5 = 16.5 -> after_armor(16.5, 2.0, 0.0).
    f.s.fixture_time(18_000, true).await;
    f.s.tick(CHARGE).await;
    let zid = f.s.fixture_mob("zombie", [0.5, 64.0, 2.5]).await;
    f.s.tick(2).await;
    f.a.send_all(vec![out::move_rot(YAW_POS_Z, 0.0, true), out::attack(zid)]);
    f.s.tick(3).await;

    let z_hp = tracked_health(&f.a, zid).expect("zombie must sync DATA_HEALTH_ID");
    let want_z_hp = 20.0 - after_armor(16.5, 2.0, 0.0);
    assert!(
        (z_hp - want_z_hp).abs() < 1e-3,
        "wooden_sword + Smite V vs zombie (2 armor): expected HP {want_z_hp}, got {z_hp}"
    );
    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `data/minecraft/enchantment/sharpness.json` adds `linear(1.0, 0.5)` ->
/// level 3 = `1.0 + 0.5 * 2 = +2.0`. `iron_sword` base `6.0` + `2.0` = `8.0`.
/// EXPECT: `iron_sword` with `enchantments: {sharpness: 3}` deals exact `8.0` (`20.0 -> 12.0`).
/// DETECTS: creative `enchantments` component ignored on weapons or wrong Sharpness formula.
#[tokio::test(start_paused = true)]
async fn sharpness_iii_via_component_adds_exact_2_0_damage() {
    let f = duel(None, &[]).await;
    apply_creative_slot(
        &f.s,
        &f.a,
        creative_slot_enchanted(&f.a, HOTBAR0 as i16, "iron_sword", &[("sharpness", 3)]),
    )
    .await;
    f.s.tick(CHARGE).await;

    f.a_hits(f.b.entity()).await;
    assert_health(
        &f.b,
        12.0,
        "iron_sword (6.0) + Sharpness III (+2.0) = 8.0 damage",
    );
    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `data/minecraft/enchantment/fire_aspect.json` (`linear(4.0, 4.0)` -> level I = `4s` = `80`t);
/// `world/entity/Entity.java:582-604` deals `1.0` `on_fire` every 20 ticks (`60, 40, 20` -> 3 hits;
/// tick 80 falls inside the melee hit's 20-tick invulnerability window).
/// EXPECT: `wooden_sword` + `fire_aspect: 1` sets `FLAG_ONFIRE` (bit 0), inflicts `3`
///   `minecraft:on_fire` damage ticks (`20 - 4 - 3 = 13.0` HP), and extinguishes after 85 ticks.
/// DETECTS: Fire Aspect I not igniting target or burning for wrong duration.
#[tokio::test(start_paused = true)]
async fn fire_aspect_i_via_component_ignites_target_for_80_ticks() {
    let f = duel(None, &[]).await;
    apply_creative_slot(
        &f.s,
        &f.a,
        creative_slot_enchanted(&f.a, HOTBAR0 as i16, "wooden_sword", &[("fire_aspect", 1)]),
    )
    .await;
    f.s.tick(CHARGE).await;

    let mb = f.b.mark();
    f.a_hits(f.b.entity()).await;
    assert_eq!(
        own_flags(&f.b).map(|b| b & 1),
        Some(1),
        "Fire Aspect I must set FLAG_ONFIRE"
    );

    f.s.tick(85).await;
    let evb = f.b.events_since(mb);
    let fire_hits = matching_damage_ticks(&f.b, &evb, f.b.entity(), "minecraft:on_fire");
    assert_eq!(
        fire_hits.len(),
        3,
        "Fire Aspect I (80t) must deal 3 on_fire ticks, got {fire_hits:?}"
    );
    assert_health(
        &f.b,
        13.0,
        "wooden_sword (4) + 3 on_fire ticks (3) = 7 total",
    );
    assert_eq!(
        own_flags(&f.b).map(|b| b & 1),
        Some(0),
        "FLAG_ONFIRE must clear after 80 ticks"
    );
    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `data/minecraft/enchantment/knockback.json` (`linear(1.0, 1.0)` -> level I = `1.0`);
/// `LivingEntity.getKnockback` (`LivingEntity.java:1681`) divides by `2.0F` -> `0.5F` extra
/// impulse passed to `Player.causeExtraKnockback`.
/// EXPECT: B receives `SetEntityMotion` matching `lp_vec3_roundtrip(knockback(default_kb, 0.5, ...))`.
/// DETECTS: Knockback I ignored or wrong impulse strength.
#[tokio::test(start_paused = true)]
async fn knockback_i_via_component_adds_extra_impulse() {
    let f = duel(None, &[]).await;
    apply_creative_slot(
        &f.s,
        &f.a,
        creative_slot_enchanted(&f.a, HOTBAR0 as i16, "wooden_sword", &[("knockback", 1)]),
    )
    .await;
    f.s.tick(CHARGE).await;

    let mb = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let base = knockback(
        [0.0; 3],
        DEFAULT_KNOCKBACK,
        A_POS[0] - B_POS[0],
        A_POS[2] - B_POS[2],
        0.0,
        true,
    );
    let r = yaw_rad(YAW_POS_X);
    let want = lp_vec3_roundtrip(knockback(
        base,
        0.5,
        f64::from(mth_sin(r)),
        -f64::from(mth_cos(r)),
        0.0,
        true,
    ));
    let got = motions(&f.b.events_since(mb), f.b.entity());
    assert_eq!(got, vec![want], "Knockback I SetEntityMotion mismatch");
    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `data/minecraft/enchantment/protection.json` (`linear(1.0, 1.0)` -> `2` EPF per piece;
/// 4 pieces = `8` EPF -> `CombatRules.getDamageAfterMagicAbsorb` multiplies by `1 - 8/25 = 0.68`).
/// Full iron armor provides `2 + 6 + 5 + 2 = 15` armor, `0` toughness.
/// EXPECT: `diamond_sword` (`7.0`) vs full iron Protection II deals exact
///   `after_armor(7.0, 15.0, 0.0) * (1.0 - 8.0 / 25.0)`.
/// DETECTS: Protection enchantment on armor component ignored or applied before armor.
#[tokio::test(start_paused = true)]
async fn protection_ii_full_iron_via_component_reduces_melee_damage() {
    let f = duel(Some("diamond_sword"), &[]).await;
    for (slot, item) in [
        (HEAD, "iron_helmet"),
        (CHEST, "iron_chestplate"),
        (LEGS, "iron_leggings"),
        (FEET, "iron_boots"),
    ] {
        apply_creative_slot(
            &f.s,
            &f.b,
            creative_slot_enchanted(&f.b, slot as i16, item, &[("protection", 2)]),
        )
        .await;
    }
    f.s.tick(CHARGE).await;

    f.a_hits(f.b.entity()).await;
    let after_arm = after_armor(7.0, 15.0, 0.0);
    let after_prot = after_arm * (1.0f32 - 8.0f32 / 25.0f32);
    assert_health(
        &f.b,
        20.0 - after_prot,
        "diamond_sword vs full iron Protection II (8 EPF)",
    );
    f.a.assert_healthy();
    f.b.assert_healthy();
}

/// VANILLA: `data/minecraft/enchantment/feather_falling.json` (`linear(3.0, 3.0)` -> level II = `6` EPF
/// for `#minecraft:is_fall` only -> `1 - 6/25 = 0.76`).
/// A 13-block fall deals `10.0` raw fall damage -> `10.0 * 0.76 = 7.6` (`20.0 -> 12.4` HP).
/// EXPECT: player wearing `iron_boots` with `feather_falling: 2` lands from a 13-block fall
///   at exact `12.4` HP with `minecraft:fall` `DamageEvent`.
/// DETECTS: Feather Falling ignored or wrong `3 * level` EPF scaling.
#[tokio::test(start_paused = true)]
async fn feather_falling_ii_via_component_reduces_fall_damage() {
    let (s, a) = solo_survival("SoftBoots", &[]).await;
    apply_creative_slot(
        &s,
        &a,
        creative_slot_enchanted(&a, FEET as i16, "iron_boots", &[("feather_falling", 2)]),
    )
    .await;
    s.tick(2).await;

    // Ascend 13 blocks while airborne, then descend cleanly to y = 64.0.
    let mut y = 64.0f64;
    let peak = 77.0f64;
    step(&s, &a, [A_POS[0], y, A_POS[2]], false).await;
    while y < peak {
        y = (y + 3.0).min(peak);
        step(&s, &a, [A_POS[0], y, A_POS[2]], false).await;
    }
    let mark = a.mark();
    while y > 65.0 {
        y -= 1.0;
        step(&s, &a, [A_POS[0], y, A_POS[2]], false).await;
    }
    step(&s, &a, [A_POS[0], 64.0, A_POS[2]], true).await;
    s.tick(2).await;

    let ev = a.events_since(mark);
    assert!(
        !matching_damage_ticks(&a, &ev, a.entity(), "minecraft:fall").is_empty(),
        "expected minecraft:fall DamageEvent:\n{}",
        quiet(&ev)
    );
    assert_health(
        &a,
        12.4,
        "13-block fall (10.0 raw) with Feather Falling II (6 EPF -> 7.6 dmg)",
    );
    a.assert_healthy();
}

/// VANILLA: `world/level/block/PowderSnowBlock.java:129-138` (`canEntityWalkOnPowderSnow`
/// returns `true` for `LivingEntity` wearing `Items.LEATHER_BOOTS`) and
/// `world/entity/LivingEntity.java:4283` (`FREEZE_IMMUNE_WEARABLES` includes `leather_boots`).
/// EXPECT: wearing `leather_boots` alone prevents powder snow freezing (`DATA_TICKS_FROZEN == 0`,
///   `health == 20.0`, no `minecraft:freeze` `DamageEvent`).
/// DETECTS: missing `leather_boots` in `FREEZE_IMMUNE_WEARABLES`.
#[tokio::test(start_paused = true)]
async fn leather_boots_also_prevent_powder_snow_freezing() {
    let (s, a) = solo_survival("SnowBoots", &[(FEET, "leather_boots", 1)]).await;
    s.fixture_block([3, 64, 0], "powder_snow", &[]).await;
    s.fixture_block([3, 65, 0], "powder_snow", &[]).await;
    s.tick(1).await;

    let mark = a.mark();
    for _ in 0..160 {
        step(&s, &a, [3.5, 64.0, 0.5], true).await;
    }
    let ev = a.events_since(mark);
    let max_frozen = ticks_frozen_in(&ev, a.entity())
        .into_iter()
        .max()
        .unwrap_or(0);
    assert_eq!(
        max_frozen, 0,
        "leather_boots must keep DATA_TICKS_FROZEN == 0"
    );
    assert_health(&a, 20.0, "leather_boots must prevent freeze damage");
    assert!(matching_damage_ticks(&a, &ev, a.entity(), "minecraft:freeze").is_empty());
    a.assert_healthy();
}

/// VANILLA: `world/entity/projectile/hurtingprojectile/windcharge/AbstractWindCharge.java:70-99`
/// (`onHitEntity`: `DamageSource source = this.damageSources().windCharge(this, owner);
/// entity.hurtServer(serverLevel, source, 1.0F); this.explode(this.position());`).
/// EXPECT: firing a `wind_charge` horizontally directly into player B deals `1.0` damage
///   (`20.0 -> 19.0`) with synced `minecraft:wind_charge` `DamageEvent`.
/// DETECTS: missing direct-hit `1.0F` `wind_charge` damage on entities.
#[tokio::test(start_paused = true)]
async fn wind_charge_direct_entity_hit_deals_1_wind_charge_damage() {
    let f = fight_with(
        Spec::survival(),
        at(A_POS, YAW_POS_X, &[(HOTBAR0, "wind_charge", 4)]),
        at([3.5, 64.0, 0.5], YAW_NEG_X, &[]),
        None,
    )
    .await;

    let mb = f.b.mark();
    f.a.send(out::use_item(0, 1, YAW_POS_X, 0.0));
    f.s.tick(8).await;

    let evb = f.b.events_since(mb);
    assert!(
        !matching_damage_ticks(&f.b, &evb, f.b.entity(), "minecraft:wind_charge").is_empty(),
        "direct wind_charge hit must emit minecraft:wind_charge DamageEvent:\n{}",
        quiet(&evb)
    );
    assert_health(&f.b, 19.0, "direct wind_charge entity hit deals 1.0 damage");
    f.a.assert_healthy();
    f.b.assert_healthy();
}
