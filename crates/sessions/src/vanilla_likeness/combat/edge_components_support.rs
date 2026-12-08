//! Shared setup for the `edge_components_*` modules: data-component-driven
//! combat (`weapon`, `blocks_attacks`, `damage_resistant`,
//! `death_protection`, `attribute_modifiers`, `minimum_attack_charge`,
//! `max_damage`/`unbreakable`) and the effect / damage-type follow-ups left
//! open by wave 1 (`combat-edge_defense.md`, `combat-edge_effects.md`).
//! Awaiting independent validation.
//!
//! Every scenario is a `Backend` function run twice by
//! `edge_melee_support::dual_cases!`: one SmolMC `#[tokio::test]` and one
//! `#[ignore = "requires stock vanilla 26.3"]` stock witness. Setup reuses
//! `edge_melee_support::arena` (two or three players, exact items through
//! `pvp_support::equip`, which takes the vanilla `/item replace` path for
//! component items), `edge_defense_support::raise_shield` and the exact
//! player-tick driver (`edge_melee_support::exact`). Helpers here only set
//! preconditions or read packets; expected values live in each test's
//! documentation block and come from `unz/` only.
use super::edge_melee_support::{NA, ND};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Component;

/// Item component `name` (without namespace) carried by the client's own
/// inventory slot, as decoded from the last authoritative sync.
pub(super) fn component(c: &Client, slot: usize, name: &str) -> Option<Component> {
    let id = vanilla::component_id(name);
    c.st()
        .inventory
        .get(slot)?
        .components
        .iter()
        .find(|(k, _)| *k == id)
        .map(|(_, v)| v.clone())
}

/// PRECONDITION: after an inventory refresh the slot carries a component
/// of `name` that `ok` accepts (proves the `/item replace` argument parsed
/// as intended on stock; SmolMC fails earlier at the operator gate).
pub(super) async fn expect_component(
    b: &Backend,
    c: &Client,
    slot: usize,
    name: &str,
    ok: impl Fn(&Component) -> bool,
) {
    b.refresh_inventory(c).await;
    let got = component(c, slot, name);
    assert!(
        got.as_ref().is_some_and(&ok),
        "PRECONDITION slot {slot} component {name}: {got:?} in {}",
        slot_show(c, slot)
    );
}

/// `ClientboundCooldownPacket`s in `ev`: (group, ticks).
pub(super) fn cooldowns(ev: &[Event]) -> Vec<(String, i32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Cooldown { group, ticks } => Some((group.clone(), *ticks)),
            _ => None,
        })
        .collect()
}

/// Sounds named `name` in `ev`.
pub(super) fn named(ev: &[Event], name: &str) -> Vec<Snd> {
    sounds(ev).into_iter().filter(|s| s.name == name).collect()
}

/// `CombatRules.getDamageAfterMagicAbsorb(damage, epf)`:
/// `damage * (1.0F - clamp(epf, 0, 20) / 25.0F)` in f32.
pub(super) fn after_epf(damage: f32, epf: f32) -> f32 {
    damage * (1.0f32 - epf.clamp(0.0, 20.0) / 25.0f32)
}

/// Gamemaster command with the default success replies of `/damage`
/// (`DamageCommand.damage`: `commands.damage.success`, console text
/// "Applied ..."). Stock console, SmolMC operator gate.
pub(super) async fn damage_cmd(b: &Backend, op: &Client, args: &str) {
    super::pvp_support::op_command(
        b,
        op,
        &format!("damage {args}"),
        "Applied ",
        "commands.damage.success[",
    )
    .await;
}

/// `/damage` whose `hurtServer` returns false (fully blocked):
/// `DamageCommand.damage` throws `ERROR_INVULNERABLE`
/// (`commands.damage.invulnerable`, "Target is invulnerable to the given
/// damage type").
pub(super) async fn damage_cmd_rejected(b: &Backend, op: &Client, args: &str) {
    super::pvp_support::op_command(
        b,
        op,
        &format!("damage {args}"),
        "invulnerable",
        "commands.damage.invulnerable",
    )
    .await;
}

/// The defender raises the use item in `slot` (36 main hand, 45 off hand)
/// facing `yaw`; reuses `edge_defense_support::raise_shield` (8 ticks, then
/// the using / off-hand flags seen by the attacker).
pub(super) async fn raise(b: &Backend, a: &Client, d: &Client, slot: usize, yaw: f32) {
    super::edge_defense_support::raise_shield(b, a, d, slot, yaw).await;
}

/// One melee hit A → D (attack + ClientTickEnd, two ticks), returning the
/// attacker's and defender's events (`pvp_layers::hit`).
pub(super) async fn hit(b: &Backend, a: &Client, d: &Client) -> (Vec<Event>, Vec<Event>) {
    super::pvp_layers::hit(b, a, d).await
}

/// EASY (`Difficulty.EASY` id 1) is the dedicated-server default
/// (`DedicatedServerProperties`); `always`-scaled damage depends on it
/// (`Player.hurtServer`: `min(d / 2 + 1, d)`).
pub(super) fn assert_easy(c: &Client) {
    assert_eq!(
        c.observed_difficulty(),
        Some(1),
        "PRECONDITION: difficulty EASY (ChangeDifficulty 1)"
    );
}

/// Names used by every scenario (`edge_melee_support::arena`).
pub(super) const A_NAME: &str = NA;
pub(super) const D_NAME: &str = ND;
