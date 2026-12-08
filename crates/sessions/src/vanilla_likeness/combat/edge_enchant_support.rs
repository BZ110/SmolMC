//! Shared setup for the `edge_enchant_*` modules: offensive enchantments and
//! attack effects (Awaiting validation).
//!
//! VANILLA SOURCES (paths relative to `unz/net/minecraft/`):
//! - `world/entity/player/Player.java` `attack` (919-980): `magicBoost =
//!   attackStrengthScale * (getEnchantedDamage(target, base) - base)` is
//!   computed from the unscaled attribute value, is never multiplied by the
//!   1.5 crit factor, and is added after it (`totalDamage = baseDamage +
//!   magicBoost`). The attack proceeds when `baseDamage > 0 || magicBoost > 0`.
//!   `attackVisualEffects` (1022-1036) calls `magicCrit` when `magicBoost > 0`.
//! - `server/level/ServerPlayer.java` `getEnchantedDamage` (2391) =
//!   `EnchantmentHelper.modifyDamage(level, getWeaponItem(), target, source,
//!   dmg)`; `crit`/`magicCrit` (1923-1930) send `ClientboundAnimatePacket(
//!   target, 1 | 2)` to the attacker and its trackers.
//! - `world/item/enchantment/EnchantmentHelper.java` `modifyDamage`,
//!   `modifyKnockback`, `doPostAttackEffects*`: `runIterationOnItem` visits
//!   every enchantment on the weapon stack with no slot or supported-item
//!   check, so a component-applied enchantment works on any item.
//! - `world/item/enchantment/LevelBasedValue.java` `Linear.calculate`
//!   (`base + perLevelAboveFirst * (float)(level - 1)`), `Fraction`.
//! - `data/minecraft/enchantment/*.json`, `data/minecraft/tags/entity_type/
//!   {sensitive_to_smite,undead,sensitive_to_bane_of_arthropods,arthropod,
//!   sensitive_to_impaling}.json`.
//! - Mob attributes: `Zombie.createAttributes` (MAX_HEALTH 20 default,
//!   ARMOR 2), `AbstractSkeleton`/`Creeper` (20), `AbstractCow`/`Pig` (10),
//!   `Sheep` (8), `Spider` (16).
//!
//! FIXTURES (setup only): stock equips items with console `item replace ...
//! with minecraft:<id>[enchantments={...},damage=N]` (`ItemArgument`,
//! `ItemEnchantments.CODEC` map form). SmolMC equips them with the vanilla
//! creative path (`ServerboundSetCreativeModeSlotPacket`, which carries any
//! component patch, `ItemStack.OPTIONAL_UNTRUSTED_STREAM_CODEC`), then
//! returns the player to survival. Both are verified by a PRECONDITION that
//! reads the exact `minecraft:enchantments` component back from the
//! authoritative inventory snapshot.
use super::formulas::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Wr;
use crate::vanilla_likeness::harness::packets::Component;
use crate::vanilla_likeness::vanilla::play_sb as sb;

pub(super) const ATK: &str = "PvpAttacker";
pub(super) const DEF: &str = "PvpDefender";
pub(super) const BYS: &str = "PvpBystander";
/// Bystander beside B for sweeps (as `sweep.rs`): B's box inflated by
/// (1, 0.25, 1) reaches z 1.8; the bystander's box spans z [1.2, 1.8];
/// distance² to A = 4 + 1 = 5 < 9 (`Player.doSweepAttack`).
pub(super) const NEAR: [f64; 3] = [2.5, 64.0, 1.5];

/// An item with an exact enchantment set and damage value.
#[derive(Clone, Copy, Debug)]
pub(super) struct Kit {
    pub item: &'static str,
    pub ench: &'static [(&'static str, i32)],
    pub damage: i32,
}
pub(super) const fn kit(item: &'static str, ench: &'static [(&'static str, i32)]) -> Kit {
    Kit {
        item,
        ench,
        damage: 0,
    }
}

/// `ItemArgument` text for console `item replace`.
pub(super) fn kit_spec(k: &Kit) -> String {
    let mut parts = Vec::new();
    if !k.ench.is_empty() {
        let e: Vec<String> = k
            .ench
            .iter()
            .map(|(n, l)| format!("\"minecraft:{n}\":{l}"))
            .collect();
        parts.push(format!("enchantments={{{}}}", e.join(",")));
    }
    if k.damage > 0 {
        parts.push(format!("damage={}", k.damage));
    }
    if parts.is_empty() {
        k.item.to_owned()
    } else {
        format!("{}[{}]", k.item, parts.join(","))
    }
}

fn slot_name(slot: usize) -> &'static str {
    match slot {
        HEAD => "armor.head",
        CHEST => "armor.chest",
        LEGS => "armor.legs",
        FEET => "armor.feet",
        36 => "hotbar.0",
        37 => "hotbar.1",
        OFFHAND => "weapon.offhand",
        _ => panic!("unsupported fixture slot {slot}"),
    }
}

pub(super) fn ench_index(c: &Client, name: &str) -> i32 {
    c.st()
        .registry_index("minecraft:enchantment", &format!("minecraft:{name}"))
        .unwrap_or_else(|| panic!("synced minecraft:enchantment registry lacks {name}"))
}

/// `ServerboundSetCreativeModeSlotPacket`: slot (short), then
/// `ItemStack.OPTIONAL_UNTRUSTED_STREAM_CODEC`: count, item id, component
/// patch (`DataComponentPatch.DELIMITED_STREAM_CODEC`: added count, removed
/// count, then type id + length-prefixed value). `enchantments` uses
/// `ItemEnchantments.STREAM_CODEC` (map of holder id, level); `damage` is a
/// VarInt.
fn creative_packet(c: &Client, slot: usize, k: &Kit) -> Vec<u8> {
    let mut comps: Vec<(i32, Vec<u8>)> = Vec::new();
    if !k.ench.is_empty() {
        let mut p = Wr::default();
        p.varint(k.ench.len() as i32);
        for &(n, l) in k.ench {
            p.varint(ench_index(c, n)).varint(l);
        }
        comps.push((vanilla::component_id("enchantments"), p.0));
    }
    if k.damage > 0 {
        let mut p = Wr::default();
        p.varint(k.damage);
        comps.push((vanilla::component_id("damage"), p.0));
    }
    let mut w = Wr::packet(sb::SET_CREATIVE_MODE_SLOT);
    w.i16(slot as i16)
        .varint(1)
        .varint(vanilla::item_id(k.item))
        .varint(comps.len() as i32)
        .varint(0);
    for (id, p) in comps {
        w.varint(id).varint(p.len() as i32).raw(&p);
    }
    w.finish()
}

/// Replaces `c`'s whole inventory with `items` and verifies every slot
/// (item, count 1, damage, exact enchantment set) from a fresh authoritative
/// snapshot. Panics with `PRECONDITION` when the backend cannot hold the kit.
pub(super) async fn equip(b: &Backend, c: &Client, name: &str, items: &[(usize, Kit)]) {
    match b {
        Backend::Stock(s) => {
            s.clear(name).await;
            for (slot, k) in items {
                s.run(
                    &format!(
                        "item replace entity {name} {} with minecraft:{} 1",
                        slot_name(*slot),
                        kit_spec(k)
                    ),
                    "Replaced ",
                )
                .await;
            }
        }
        Backend::SmolMc(s) => {
            let plain: Vec<(usize, &str, i32)> = items
                .iter()
                .filter(|(_, k)| k.ench.is_empty() && k.damage == 0)
                .map(|(sl, k)| (*sl, k.item, 1))
                .collect();
            s.fixture_inventory(c, &plain).await;
            let special: Vec<&(usize, Kit)> = items
                .iter()
                .filter(|(_, k)| !k.ench.is_empty() || k.damage > 0)
                .collect();
            if !special.is_empty() {
                let prev = c.st().game_mode.unwrap_or(0) as u8;
                s.fixture_game_mode(c, 1).await;
                s.tick(1).await;
                for (slot, k) in special {
                    c.send(creative_packet(c, *slot, k));
                    s.settle().await;
                }
                s.tick(1).await;
                s.fixture_game_mode(c, prev).await;
                s.tick(1).await;
            }
        }
    }
    b.tick_bulk(2).await;
    b.refresh_inventory(c).await;
    for (slot, k) in items {
        let (shown, got) = {
            let st = c.st();
            let stack = st.inventory.get(*slot).cloned().unwrap_or_default();
            (stack.show(), stack)
        };
        let want_ench: Vec<(i32, i32)> = {
            let mut v: Vec<(i32, i32)> =
                k.ench.iter().map(|&(n, l)| (ench_index(c, n), l)).collect();
            v.sort();
            v
        };
        let got_ench: Vec<(i32, i32)> = {
            let mut v: Vec<(i32, i32)> = got
                .components
                .iter()
                .filter_map(|(id, comp)| match comp {
                    Component::Enchantments(e) if *id == vanilla::component_id("enchantments") => {
                        Some(e.clone())
                    }
                    _ => None,
                })
                .flatten()
                .collect();
            v.sort();
            v
        };
        assert!(
            got.name() == k.item
                && got.count == 1
                && got.damage().unwrap_or(0) == k.damage
                && got_ench == want_ench,
            "PRECONDITION: slot {slot} must hold {} (enchantments {:?} as registry ids {want_ench:?}); got {shown}",
            kit_spec(k),
            k.ench
        );
    }
}

/// The arena: attacker A at `A_POS` facing +x, optional defender B at
/// `B_POS` facing A, optional bystander C at `NEAR`. Night (time 18000) so
/// undead do not burn; natural regeneration and mob spawning off on stock
/// (`GameRules.NATURAL_HEALTH_REGENERATION`, `SPAWN_MOBS`); SmolMC players
/// at food 17 / saturation 0 (`FoodData.tick` neither heals nor starves).
pub(super) struct Arena {
    pub a: Client,
    pub d: Option<Client>,
    pub c: Option<Client>,
}
impl Arena {
    pub fn d(&self) -> &Client {
        self.d.as_ref().expect("arena has no defender")
    }
    pub fn c(&self) -> &Client {
        self.c.as_ref().expect("arena has no bystander")
    }
}

pub(super) async fn arena(b: &Backend, defender: bool, bystander: bool) -> Arena {
    let a = b.join(ATK).await;
    let d = if defender {
        Some(b.join(DEF).await)
    } else {
        None
    };
    let c = if bystander {
        Some(b.join(BYS).await)
    } else {
        None
    };
    b.freeze().await;
    if let Backend::Stock(s) = b {
        s.run(
            "gamerule natural_health_regeneration false",
            "natural_health_regeneration",
        )
        .await;
        s.run("gamerule spawn_mobs false", "spawn_mobs").await;
    }
    b.time_set(18000).await;
    b.move_player(&a, ATK, A_POS, Some((YAW_POS_X, 0.0))).await;
    if let Some(d) = &d {
        b.move_player(d, DEF, B_POS, Some((YAW_NEG_X, 0.0))).await;
    }
    if let Some(c) = &c {
        b.move_player(c, BYS, NEAR, Some((YAW_NEG_X, 0.0))).await;
    }
    // Same known position twice so the last client movement is zero
    // (`handlePlayerKnownMovement`; sweep condition).
    a.send_all(vec![
        out::move_pos_rot(A_POS, YAW_POS_X, 0.0, true),
        out::client_tick_end(),
    ]);
    if let Some(d) = &d {
        d.send_all(vec![
            out::move_pos_rot(B_POS, YAW_NEG_X, 0.0, true),
            out::client_tick_end(),
        ]);
    }
    if let Some(c) = &c {
        c.send_all(vec![
            out::move_pos_rot(NEAR, YAW_NEG_X, 0.0, true),
            out::client_tick_end(),
        ]);
    }
    b.quiet().await;
    b.tick_bulk(2).await;
    equip(b, &a, ATK, &[]).await;
    if let Some(d) = &d {
        equip(b, d, DEF, &[]).await;
    }
    if let Some(c) = &c {
        equip(b, c, BYS, &[]).await;
    }
    if let Backend::SmolMc(s) = b {
        for cl in [Some(&a), d.as_ref(), c.as_ref()].into_iter().flatten() {
            s.fixture_vitals(cl, 20.0, 17, 0.0, 0.0).await;
        }
    }
    b.tick_bulk(CHARGE).await;
    for cl in [d.as_ref(), c.as_ref()].into_iter().flatten() {
        let id = cl.entity();
        b.until(&a, 10, "PRECONDITION: target player tracked by A", |st| {
            st.entities.contains_key(&id)
        })
        .await;
        assert_health(cl, 20.0, "PRECONDITION: healthy target");
    }
    assert_health(&a, 20.0, "PRECONDITION: healthy attacker");
    Arena { a, d, c }
}

/// Puts `kit` in A's main hand (hotbar 0, selected) plus `extra` slots and
/// waits until the charge is full (`Player.tick` resets the ticker when the
/// main-hand stack changes; the slowest weapon here, the trident, needs
/// 18.2 ticks, `CHARGE` is 40).
pub(super) async fn arm(b: &Backend, ar: &Arena, k: Kit, extra: &[(usize, Kit)]) {
    let mut items = vec![(HOTBAR0, k)];
    items.extend_from_slice(extra);
    equip(b, &ar.a, ATK, &items).await;
    b.tick_bulk(CHARGE).await;
}

/// Restores a target player's health between rows of a stock matrix
/// (`effect give ... instant_health`, `InstantenousMobEffect` heals
/// `4 << amplifier`) and lets the damage-cooldown window pass.
pub(super) async fn heal(b: &Backend, c: &Client, name: &str) {
    match b {
        Backend::Stock(s) => {
            s.run(
                &format!("effect give {name} minecraft:instant_health 1 5"),
                "Applied effect",
            )
            .await;
        }
        Backend::SmolMc(s) => s.fixture_vitals(c, 20.0, 17, 0.0, 0.0).await,
    }
    b.tick_bulk(CHARGE).await;
    assert_health(c, 20.0, "PRECONDITION: target healed between rows");
}

/// Removes every non-player entity without loot or death events (stock:
/// teleport below `minY - 64`, `Entity.checkBelowWorld` discards). Only
/// stock matrices reuse an arena; a SmolMC test runs one row.
pub(super) async fn clear_mobs(b: &Backend) {
    if let Backend::Stock(s) = b {
        let m = s.mark();
        s.command("tp @e[type=!minecraft:player] 0 -300 0");
        s.wait_line(
            m,
            |l| l.contains("Teleported") || l.contains("No entity was found"),
            std::time::Duration::from_secs(20),
            "clear mobs",
        )
        .await;
        s.step_bulk(3).await;
    }
}

/// A attacks `target` and two ticks pass. Returns A's events.
pub(super) async fn strike(b: &Backend, a: &Client, target: i32) -> Vec<Event> {
    let m = a.mark();
    a.send_all(vec![out::attack(target), out::client_tick_end()]);
    b.quiet().await;
    b.tick_bulk(2).await;
    a.events_since(m)
}

/// Mobs SmolMC can spawn (plus the spider, the only arthropod used).
#[derive(Clone, Copy, Debug)]
pub(super) struct Mob {
    pub kind: &'static str,
    pub health: f32,
    pub armor: f32,
    pub undead: bool,
    pub arthropod: bool,
}
pub(super) const ZOMBIE: Mob = Mob {
    kind: "zombie",
    health: 20.0,
    armor: 2.0,
    undead: true,
    arthropod: false,
};
pub(super) const SKELETON: Mob = Mob {
    kind: "skeleton",
    health: 20.0,
    armor: 0.0,
    undead: true,
    arthropod: false,
};
pub(super) const CREEPER: Mob = Mob {
    kind: "creeper",
    health: 20.0,
    armor: 0.0,
    undead: false,
    arthropod: false,
};
pub(super) const COW: Mob = Mob {
    kind: "cow",
    health: 10.0,
    armor: 0.0,
    undead: false,
    arthropod: false,
};
pub(super) const PIG: Mob = Mob {
    kind: "pig",
    health: 10.0,
    armor: 0.0,
    undead: false,
    arthropod: false,
};
pub(super) const SHEEP: Mob = Mob {
    kind: "sheep",
    health: 8.0,
    armor: 0.0,
    undead: false,
    arthropod: false,
};
pub(super) const SPIDER: Mob = Mob {
    kind: "spider",
    health: 16.0,
    armor: 0.0,
    undead: false,
    arthropod: true,
};

/// Target of a row: the defender player or a fresh mob at `B_POS`.
#[derive(Clone, Copy, Debug)]
pub(super) enum Tgt {
    Player,
    Mob(Mob),
}
impl Tgt {
    pub fn undead(self) -> bool {
        matches!(self, Tgt::Mob(m) if m.undead)
    }
    pub fn arthropod(self) -> bool {
        matches!(self, Tgt::Mob(m) if m.arthropod)
    }
    pub fn max_health(self) -> f32 {
        match self {
            Tgt::Player => 20.0,
            Tgt::Mob(m) => m.health,
        }
    }
    pub fn armor(self) -> f32 {
        match self {
            Tgt::Player => 0.0,
            Tgt::Mob(m) => m.armor,
        }
    }
}

/// Spawns the row's mob (stock: NoAI, no `finalizeSpawn`, see
/// `SummonCommand.createEntity`) or returns the defender's id.
pub(super) async fn target_id(b: &Backend, ar: &Arena, t: Tgt) -> i32 {
    match t {
        Tgt::Player => ar.d().entity(),
        Tgt::Mob(m) => {
            let id = b.summon_mob(&ar.a, m.kind, B_POS).await;
            b.until(&ar.a, 10, "PRECONDITION: mob tracked with health", |st| {
                st.entities
                    .get(&id)
                    .is_some_and(|e| matches!(e.meta.get(&9), Some(MetaValue::Float(_))))
            })
            .await;
            assert_eq!(
                tracked_health(&ar.a, id),
                Some(m.health),
                "PRECONDITION: fresh {} at max health",
                m.kind
            );
            id
        }
    }
}

/// Current health of the row's target as A (or the defender) sees it.
pub(super) fn target_health(ar: &Arena, t: Tgt, id: i32) -> f32 {
    match t {
        Tgt::Player => health(ar.d()),
        Tgt::Mob(_) => tracked_health(&ar.a, id).expect("mob health metadata"),
    }
}

/// `Item` attack damage attribute (`Player.createAttributes` base 1 plus the
/// main-hand modifier; `ToolMaterial` bonus WOOD 0, STONE 1, IRON 2,
/// DIAMOND 3, NETHERITE 4; sword baseline 3, axe 5 (diamond); trident 8
/// (`TridentItem.createAttributes`); mace 5 (`MaceItem.createAttributes`)).
pub(super) fn attr_of(item: &str) -> f32 {
    match item {
        "wooden_sword" => attack_damage(3.0, 0.0),
        "stone_sword" => attack_damage(3.0, 1.0),
        "iron_sword" => attack_damage(3.0, 2.0),
        "diamond_sword" => attack_damage(3.0, 3.0),
        "netherite_sword" => attack_damage(3.0, 4.0),
        "diamond_axe" => attack_damage(5.0, 3.0),
        "trident" => (BASE_ATTACK_DAMAGE + 8.0) as f32,
        "stick" | "air" => BASE_ATTACK_DAMAGE as f32,
        other => panic!("attack damage of {other} not tabulated"),
    }
}

/// `LevelBasedValue.Linear.calculate`: `base + perLevelAboveFirst * (float)(level - 1)`.
pub(super) fn linear(base: f32, per: f32, level: i32) -> f32 {
    base + per * (level - 1) as f32
}

/// Sum of `minecraft:damage` add effects of `ench` against `t`
/// (`EnchantmentHelper.modifyDamage`; sharpness linear(1, 0.5) always;
/// smite / bane / impaling linear(2.5, 2.5) only for
/// `#sensitive_to_smite` (= `#undead`) / `#sensitive_to_bane_of_arthropods`
/// (= `#arthropod`) / `#sensitive_to_impaling` (= `#aquatic`, none here)).
pub(super) fn damage_bonus(attr: f32, ench: &[(&str, i32)], t: Tgt) -> f32 {
    let mut v = attr;
    for &(n, l) in ench {
        v = match n {
            "sharpness" => v + linear(1.0, 0.5, l),
            "smite" if t.undead() => v + linear(2.5, 2.5, l),
            "bane_of_arthropods" if t.arthropod() => v + linear(2.5, 2.5, l),
            _ => v,
        };
    }
    v - attr
}

/// `Player.attack` damage for attribute `attr`, enchantment bonus `add`,
/// strength scale `s` and crit flag (item bonus 0 for swords/axes/trident).
pub(super) fn melee_ench(attr: f32, add: f32, s: f32, crit: bool) -> f32 {
    let magic = s * ((attr + add) - attr);
    let mut base = attr * damage_factor(s);
    if crit {
        base *= 1.5f32;
    }
    base + magic
}

/// `ClientboundAnimatePacket` actions for `target` (1 crit, 2 magic crit).
pub(super) fn animations(ev: &[Event], target: i32, action: u8) -> usize {
    ev.iter()
        .filter(|e| matches!(e.pkt, Cb::Animate { id, action: a } if id == target && a == action))
        .count()
}

/// Shared flag bit 0 (`Entity.FLAG_ONFIRE`) of a tracked entity, or of the
/// viewer itself when `id` is the viewer's own entity.
pub(super) fn on_fire(viewer: &Client, id: i32) -> bool {
    let st = viewer.st();
    let meta = if id == st.entity {
        st.self_meta.get(&0).cloned()
    } else {
        st.entities.get(&id).and_then(|e| e.meta.get(&0).cloned())
    };
    matches!(meta, Some(MetaValue::Byte(b)) if b & 1 != 0)
}

/// `DamageEvent`s for `victim` whose type is `entry`.
pub(super) fn damage_of_type(viewer: &Client, ev: &[Event], victim: i32, entry: &str) -> usize {
    let want = viewer
        .st()
        .registry_index("minecraft:damage_type", entry)
        .unwrap_or_else(|| panic!("damage_type registry lacks {entry}"));
    damage_events(ev, victim)
        .iter()
        .filter(|(t, _, _, _)| *t == want)
        .count()
}

/// Runs console `cmd` on stock, or the operator gate plus the real chat
/// command on SmolMC (`pvp_support::op_command`).
pub(super) async fn op(b: &Backend, operator: &Client, cmd: &str, stock_feedback: &str, key: &str) {
    super::pvp_support::op_command(b, operator, cmd, stock_feedback, key).await;
}
