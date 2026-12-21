//! # Combat parity: melee attacks and the damage pipeline
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `server/network/ServerGamePacketListenerImpl.java` `handleAttack`
//!   (loaded/spectator/border/reach/piercing/self/item checks), `handlePunch`,
//!   `handleClientCommand` (PERFORM_RESPAWN), `hasClientLoaded`.
//! - `world/entity/player/Player.java` `attack`, `canCriticalAttack`,
//!   `isSweepAttack`, `doSweepAttack`, `attackVisualEffects`,
//!   `damageStatsAndHearts`, `itemAttackInteraction`, `causeExtraKnockback`,
//!   `getAttackStrengthScale`, `baseDamageScaleFactor`, `hurtServer`,
//!   `actuallyHurt`, `tick` (attackStrengthTicker), `playSound`.
//! - `world/entity/LivingEntity.java` `hurtServer` (damageCooldownTime /
//!   lastHurt window), `applyItemBlocking`, `dealDefaultKnockback`,
//!   `knockback`, `getDamageAfterArmorAbsorb`, `doHurtEquipment`, `die`,
//!   `tickDeath`.
//! - `server/level/ServerPlayer.java` `hurtServer` (PvP), `die`,
//!   `indicateDamage`, `crit`, `isInvulnerableTo`, `tick`.
//! - `world/damagesource/CombatRules.java`, `world/item/ToolMaterial.java`,
//!   `world/item/Items.java`, `world/item/equipment/ArmorMaterials.java`,
//!   `world/item/component/{Weapon,BlocksAttacks,AttackRange}.java`.
//!
//! GEOMETRY used by most tests (flat world, grass top y=63, so feet y=64):
//! attacker A at (0.5, 64, 0.5) facing +x (yaw -90), victim B at
//! (2.5, 64, 0.5) facing A (yaw 90). The eye-to-hitbox distance is 1.7,
//! inside the survival attack reach of 6.0 (`AttackRange.defaultFor`: max 3.0,
//! margin 0, plus handleAttack's 3.0 buffer).
//!
//! TIMING: vanilla runs packet handlers between ticks and increments
//! `attackStrengthTicker` and decrements `damageCooldownTime` once per tick
//! (`Player.tick`, `ServerPlayer.tick`/`LivingEntity.baseTick`). An action
//! sent `k` harness ticks after another therefore sees exactly `k` ticks.
//!
//! Status: every test is NEWLY AUTHORED and AWAITING INDEPENDENT VALIDATION.
pub mod formulas;

mod armor;
mod armor_catalog;
mod cooldown;
mod crit;
mod damage_matrix;
mod damage_types_deep;
mod death;
mod enchantments_catalog;
mod enchantments_totem;
mod feedback;
mod generated_damage_types;
mod knockback;
mod mobs;
mod shield;
mod sweep;
mod validation;
mod weapons;
mod weapons_catalog;

use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

pub const A_POS: [f64; 3] = [0.5, 64.0, 0.5];
pub const B_POS: [f64; 3] = [2.5, 64.0, 0.5];
/// Third player used as a fresh second target (in front of A when A faces +z).
pub const C_POS: [f64; 3] = [0.5, 64.0, 3.0];
/// Yaw facing +x (`calculateViewVector`: x = -sin(yaw)).
pub const YAW_POS_X: f32 = -90.0;
/// Yaw facing -x.
pub const YAW_NEG_X: f32 = 90.0;
/// Yaw facing +z.
pub const YAW_POS_Z: f32 = 0.0;
/// Ticks every test waits after equipping so the attack is at full strength
/// (`getAttackStrengthScale` clamps at 1.0 once the ticker reaches the
/// slowest delay used here, the mace's 33.3 ticks).
pub const CHARGE: u64 = 40;

/// Inventory menu slots (`InventoryMenu`): armour head 5, chest 6, legs 7,
/// feet 8, hotbar 36-44, offhand 45.
pub const HEAD: usize = 5;
pub const CHEST: usize = 6;
pub const LEGS: usize = 7;
pub const FEET: usize = 8;
pub const HOTBAR0: usize = 36;
pub const OFFHAND: usize = 45;

pub struct Fighter<'a> {
    pub pos: [f64; 3],
    pub yaw: f32,
    pub items: &'a [(usize, &'a str, i32)],
}
pub fn at<'a>(pos: [f64; 3], yaw: f32, items: &'a [(usize, &'a str, i32)]) -> Fighter<'a> {
    Fighter { pos, yaw, items }
}

pub struct Fight {
    pub s: Server,
    pub a: Client,
    pub b: Client,
    pub c: Option<Client>,
}

/// Starts a server, joins A and B (and C), places them with two identical
/// position packets one tick apart (so the last known client movement is
/// zero, `ServerGamePacketListenerImpl.handlePlayerKnownMovement`), replaces
/// every inventory with exactly the fixture items (empty if none: SmolMC's
/// starter kit is a separate POLICY defect) and waits `CHARGE` ticks.
pub async fn fight_with(
    spec: Spec,
    a: Fighter<'_>,
    b: Fighter<'_>,
    c: Option<Fighter<'_>>,
) -> Fight {
    let s = Server::start(spec).await;
    let ca = s.join("A").await;
    let cb = s.join("B").await;
    let cc = match &c {
        Some(_) => Some(s.join("C").await),
        None => None,
    };
    s.tick(2).await;
    for _ in 0..2 {
        place(&ca, a.pos, a.yaw, true);
        place(&cb, b.pos, b.yaw, true);
        if let (Some(cc), Some(c)) = (&cc, &c) {
            place(cc, c.pos, c.yaw, true);
        }
        s.tick(1).await;
    }
    // Always replace the inventories, even with nothing: a vanilla player
    // joins with an empty inventory (no starter kit), and every expectation
    // here assumes exactly the listed items.
    s.fixture_inventory(&ca, a.items).await;
    s.fixture_inventory(&cb, b.items).await;
    if let (Some(cc), Some(c)) = (&cc, &c) {
        s.fixture_inventory(cc, c.items).await;
    }
    // Food 17, saturation 0: `FoodData.tick` neither regenerates (needs food
    // >= 18) nor starves (needs food 0), so health only changes by combat.
    for c in [Some(&ca), Some(&cb), cc.as_ref()].into_iter().flatten() {
        s.fixture_vitals(c, 20.0, 17, 0.0, 0.0).await;
    }
    s.tick(CHARGE).await;
    Fight {
        s,
        a: ca,
        b: cb,
        c: cc,
    }
}
/// Standard duel: A (with `weapon` in hotbar slot 0, selected by default)
/// attacks B; B wears `b_items`.
pub async fn duel(weapon: Option<&str>, b_items: &[(usize, &str, i32)]) -> Fight {
    let w: Vec<(usize, &str, i32)> = weapon.map(|w| vec![(HOTBAR0, w, 1)]).unwrap_or_default();
    fight_with(
        Spec::survival(),
        at(A_POS, YAW_POS_X, &w),
        at(B_POS, YAW_NEG_X, b_items),
        None,
    )
    .await
}
/// Duel plus a third player C at `C_POS` (C faces -z, towards A).
pub async fn trio(weapon: Option<&str>) -> Fight {
    let w: Vec<(usize, &str, i32)> = weapon.map(|w| vec![(HOTBAR0, w, 1)]).unwrap_or_default();
    fight_with(
        Spec::survival(),
        at(A_POS, YAW_POS_X, &w),
        at(B_POS, YAW_NEG_X, &[]),
        Some(at(C_POS, 180.0, &[])),
    )
    .await
}

impl Fight {
    pub fn c(&self) -> &Client {
        self.c.as_ref().expect("fight has no third player")
    }
    /// A attacks `target` and two ticks pass.
    pub async fn a_hits(&self, target: i32) {
        self.a.send(out::attack(target));
        self.s.tick(2).await;
    }
    /// A turns to face +z and attacks C in the same packet-handling gap.
    pub fn a_hits_c_now(&self) {
        self.a.send_all(vec![
            out::move_rot(YAW_POS_Z, 0.0, true),
            out::attack(self.c().entity()),
        ]);
    }
    /// A turns back to face +x and attacks B in the same gap.
    pub fn a_hits_b_now(&self) {
        self.a.send_all(vec![
            out::move_rot(YAW_POS_X, 0.0, true),
            out::attack(self.b.entity()),
        ]);
    }
}

/// One ServerboundMovePlayerPacket.PosRot (vanilla disconnects a client that
/// sends two position packets in one tick: `receivedPositionThisTick`).
pub fn place(c: &Client, pos: [f64; 3], yaw: f32, on_ground: bool) {
    c.st().position = Some(pos);
    c.send(out::move_pos_rot(pos, yaw, 0.0, on_ground));
}

pub fn health(c: &Client) -> f32 {
    let st = c.st();
    st.health
        .unwrap_or_else(|| panic!("{} never received SetHealth", st.name))
        .0
}
pub fn food(c: &Client) -> i32 {
    c.st().health.expect("no SetHealth").1
}

/// Asserts the client's last SetHealth health equals `want` exactly.
pub fn assert_health(c: &Client, want: f32, what: &str) {
    let got = health(c);
    assert!(
        got == want,
        "{what}: vanilla health {want} ({:#x}), got {got} ({:#x}); last events:\n{}",
        want.to_bits(),
        got.to_bits(),
        tail(c, 30)
    );
}
pub fn tail(c: &Client, n: usize) -> String {
    let ev = c.st().events.clone();
    let ev: Vec<Event> = ev.into_iter().filter(|e| !is_noise(&e.pkt)).collect();
    fmt_events(&ev[ev.len().saturating_sub(n)..])
}
pub fn is_noise(p: &Cb) -> bool {
    matches!(
        p,
        Cb::Chunk { .. }
            | Cb::ChunkBatchStart
            | Cb::ChunkBatchFinished { .. }
            | Cb::KeepAlive { .. }
            | Cb::ForgetChunk { .. }
            | Cb::ChunkCacheCenter { .. }
    )
}
pub fn quiet(ev: &[Event]) -> String {
    let v: Vec<Event> = ev.iter().filter(|e| !is_noise(&e.pkt)).cloned().collect();
    fmt_events(&v)
}

/// A sound as decoded from ClientboundSoundPacket (`SoundEvent.STREAM_CODEC`
/// holder: registry reference id+1 or inline identifier).
#[derive(Debug, Clone)]
pub struct Snd {
    pub name: String,
    pub inline: bool,
    pub source: i32,
    pub pos: [i32; 3],
    pub volume: f32,
    pub pitch: f32,
    pub tick: u64,
}
pub fn sounds(ev: &[Event]) -> Vec<Snd> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Sound {
                sound,
                inline,
                source,
                pos,
                volume,
                pitch,
                ..
            } => Some(Snd {
                name: match inline {
                    Some(n) => n.strip_prefix("minecraft:").unwrap_or(n).to_owned(),
                    None => vanilla::sound_name(*sound).to_owned(),
                },
                inline: inline.is_some(),
                source: *source,
                pos: *pos,
                volume: *volume,
                pitch: *pitch,
                tick: e.tick,
            }),
            _ => None,
        })
        .collect()
}
pub fn sound_names(ev: &[Event]) -> Vec<String> {
    sounds(ev).into_iter().map(|s| s.name).collect()
}
pub fn has_sound(ev: &[Event], name: &str) -> bool {
    sounds(ev).iter().any(|s| s.name == name)
}
/// `SoundSource` ordinals (`sounds/SoundSource.java`).
pub const SRC_HOSTILE: i32 = 5;
pub const SRC_NEUTRAL: i32 = 6;
pub const SRC_PLAYERS: i32 = 7;
/// `ClientboundSoundPacket`: `(int)(x * 8.0D)`.
pub fn sound_pos(p: [f64; 3]) -> [i32; 3] {
    [
        (p[0] * 8.0) as i32,
        (p[1] * 8.0) as i32,
        (p[2] * 8.0) as i32,
    ]
}

pub fn damage_events(ev: &[Event], victim: i32) -> Vec<(i32, i32, i32, Option<[f64; 3]>)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::DamageEvent {
                id,
                source_type,
                cause,
                direct,
                pos,
            } if *id == victim => Some((*source_type, *cause, *direct, *pos)),
            _ => None,
        })
        .collect()
}
pub fn motions(ev: &[Event], id: i32) -> Vec<[f64; 3]> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityMotion { id: i, vel } if *i == id => Some(*vel),
            _ => None,
        })
        .collect()
}
pub fn entity_events(ev: &[Event], id: i32) -> Vec<i8> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityEvent { id: i, event } if *i == id => Some(*event),
            _ => None,
        })
        .collect()
}
/// Health (`LivingEntity.DATA_HEALTH_ID`, index 9: Entity defines 0-7,
/// LivingEntity flags 8, health 9) of a tracked entity as last synced.
pub fn tracked_health(c: &Client, id: i32) -> Option<f32> {
    match c.st().entities.get(&id)?.meta.get(&9)? {
        MetaValue::Float(h) => Some(*h),
        _ => None,
    }
}
/// `Entity.DATA_SHARED_FLAGS_ID` (index 0) of the client's own entity.
pub fn own_flags(c: &Client) -> Option<i8> {
    match c.st().self_meta.get(&0)? {
        MetaValue::Byte(b) => Some(*b),
        _ => None,
    }
}
/// Shared flag bit 3: sprinting (`Entity.FLAG_SPRINTING`).
pub const FLAG_SPRINTING: i8 = 1 << 3;

/// `ItemStack.getDamageValue` of the stack in `slot` of the client's
/// inventory view: the `minecraft:damage` component, 0 when absent (the
/// prototype default). `None` only if the slot holds no item.
pub fn slot_damage(c: &Client, slot: usize) -> Option<i32> {
    let st = c.st();
    let s = st.inventory.get(slot)?;
    if s.is_empty() {
        None
    } else {
        Some(s.damage().unwrap_or(0))
    }
}
pub fn slot_show(c: &Client, slot: usize) -> String {
    c.st()
        .inventory
        .get(slot)
        .map(|s| s.show())
        .unwrap_or_else(|| "<no slot>".into())
}
pub fn player_attack_type(c: &Client) -> i32 {
    c.st()
        .registry_index("minecraft:damage_type", "minecraft:player_attack")
        .expect("damage_type registry lacks minecraft:player_attack")
}

mod pvp_layers;

mod pvp_breaks;

mod pvp_selection;

mod pvp_projectiles;

mod pvp_spear;

mod pvp_shield_tools;

mod pvp_teams;

mod pvp_crossbow;

mod pvp_statistics;

mod pvp_death_visibility;

mod pvp_kinetic;

mod pvp_riptide;

mod pvp_mace;

mod pvp_ammo;
mod pvp_death_routing;
mod pvp_kinetic_motion;
mod pvp_mace_tiers;
mod pvp_quick_charge;
mod pvp_scoreboard;
mod pvp_support;
mod pvp_team_projectiles;
mod pvp_trident;

// Combat edge-case expansion (2026-12-07)
mod edge_advancements_mobvictim;
mod edge_audit_enchant;
mod edge_audit_events;
mod edge_audit_exhaustion;
mod edge_audit_hazards;
mod edge_audit_lunge;
mod edge_audit_mobtags;
mod edge_audit_scaling;
mod edge_audit_sounds;
mod edge_audit_states;
mod edge_audit_support;
mod edge_components_attrs;
mod edge_components_blocks;
mod edge_components_env;
mod edge_components_resist;
mod edge_components_support;
mod edge_components_weapon;
mod edge_death2_combat;
mod edge_death2_falls;
mod edge_death2_misc;
mod edge_death2_respawn;
mod edge_death2_support;
mod edge_death_common;
mod edge_death_drops;
mod edge_death_falls;
mod edge_death_messages;
mod edge_death_respawn;
mod edge_death_rules;
mod edge_death_tracker;
mod edge_defense_components;
mod edge_defense_enchant;
mod edge_defense_shield;
mod edge_defense_support;
mod edge_defense_tags;
mod edge_defense_totem;
mod edge_defense_wear;
mod edge_effects_attack;
mod edge_effects_instant;
mod edge_effects_lifecycle;
mod edge_effects_periodic;
mod edge_effects_stock;
mod edge_effects_support;
mod edge_enchant_command;
mod edge_enchant_damage;
mod edge_enchant_items;
mod edge_enchant_knockback_fire;
mod edge_enchant_stacking;
mod edge_enchant_support;
mod edge_melee_charge;
mod edge_melee_crit;
mod edge_melee_knockback;
mod edge_melee_support;
mod edge_melee_sweep;
mod edge_melee_validation;
mod edge_melee_weapons;
mod edge_melee_window;
mod edge_mobcfg_creeper;
mod edge_mobcfg_hostiles;
mod edge_mobcfg_support;
mod edge_mobcfg_sweep;
mod edge_mobcfg_targets;
mod edge_mobcfg_weapons;
mod edge_mobs_explosions;
mod edge_mobs_skeleton;
mod edge_mobs_support;
mod edge_mobs_zombie;
mod edge_proj2_loyalty;
mod edge_proj2_modes;
mod edge_proj2_pickup;
mod edge_proj2_potions;
mod edge_proj2_punch;
mod edge_proj2_support;
mod edge_proj2_team;
mod edge_proj2_trident;
mod edge_proj_draw;
mod edge_proj_guard;
mod edge_proj_lifecycle;
mod edge_proj_power;
mod edge_proj_support;
mod edge_proj_throwables;
mod edge_proj_trident;
mod edge_proj_window;
mod edge_residual_anger;
mod edge_residual_dimension;
mod edge_residual_elytra;
mod edge_residual_mobs;
mod edge_residual_support;
mod edge_targets_hanging;
mod edge_targets_special;
mod edge_targets_stands;
mod edge_targets_support;
mod edge_targets_vehicles;
