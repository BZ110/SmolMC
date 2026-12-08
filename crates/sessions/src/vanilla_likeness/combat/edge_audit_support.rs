//! Shared setup for the completeness-audit modules (`edge_audit_*`).
//! Status: every test using these is AWAITING INDEPENDENT VALIDATION.
//!
//! The audit matrix lives in `docs/vanilla-likeness/areas/combat-edge_audit.md`.
//! These helpers only trigger mechanics or read packets; none computes an
//! expected value. Expectations live in each test's documentation block and
//! come from `unz/` (paths relative to `unz/net/minecraft/`).
//!
//! Setup reuses the wave-1 helpers: `edge_death_common::duelists` (two
//! players, `PvpAttacker` at `A_POS` and `PvpDefender` at `B_POS`, full
//! health, no natural regeneration), `edge_death_common::{damage, gamerule,
//! weaken}` (operator commands: console on stock, operator gate plus a real
//! chat command on SmolMC), `pvp_support::op_command` and the exact
//! player-tick driver.
use super::pvp_support::op_command;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// Player hurt/death sounds and the thorns secondary sound
/// (`sounds/SoundEvents.java`: `PLAYER_HURT*`, `PLAYER_DEATH`, `THORNS_HIT`).
pub(super) fn hurt_family(ev: &[Event]) -> Vec<Snd> {
    sounds(ev)
        .into_iter()
        .filter(|s| {
            s.name.starts_with("entity.player.hurt")
                || s.name == "entity.player.death"
                || s.name == "enchant.thorns.hit"
        })
        .collect()
}
/// (name, source, position, volume, pitch) of each sound, for exact comparison.
pub(super) fn sound_rows(v: &[Snd]) -> Vec<(String, i32, [i32; 3], f32, f32)> {
    v.iter()
        .map(|s| (s.name.clone(), s.source, s.pos, s.volume, s.pitch))
        .collect()
}
/// (name, source, volume, pitch) of each sound (position not compared).
pub(super) fn sound_rows_unplaced(v: &[Snd]) -> Vec<(String, i32, f32, f32)> {
    v.iter()
        .map(|s| (s.name.clone(), s.source, s.volume, s.pitch))
        .collect()
}

/// DamageEvents for `victim` as damage-type names (observer's synced
/// `minecraft:damage_type` registry order), with arrival ticks.
pub(super) fn typed_hits(observer: &Client, ev: &[Event], victim: i32) -> Vec<(u64, String)> {
    super::edge_effects_support::damage_types(observer, ev, victim)
}
/// Number of DamageEvents of damage type `name` for `victim` in `ev`.
pub(super) fn count_hits(observer: &Client, ev: &[Event], victim: i32, name: &str) -> usize {
    let want = format!("minecraft:{name}");
    typed_hits(observer, ev, victim)
        .into_iter()
        .filter(|(_, t)| *t == want)
        .count()
}

/// `/summon minecraft:<kind> x y z [nbt]` through the vanilla command path
/// (`server/commands/SummonCommand.java`): console on stock, operator gate
/// plus a real chat command on SmolMC (`MISSING FUNCTIONALITY` until an
/// operator grant exists). Returns the entity id from the first AddEntity of
/// that type that `observer` receives.
pub(super) async fn summon_cmd(
    b: &Backend,
    op: &Client,
    observer: &Client,
    kind: &str,
    pos: [f64; 3],
    nbt: Option<&str>,
) -> i32 {
    let want = vanilla::entity_type(kind);
    let mark = observer.mark();
    let nbt = nbt.map(|n| format!(" {n}")).unwrap_or_default();
    let cmd = format!(
        "summon minecraft:{kind} {} {} {}{nbt}",
        pos[0], pos[1], pos[2]
    );
    op_command(b, op, &cmd, "Summoned new ", "commands.summon.success[").await;
    b.tick_bulk(1).await;
    observer
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind: k, .. } if k == want => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("PRECONDITION: /summon {kind} sent no AddEntity to the observer"))
}

/// `/damage <target> <amount> minecraft:<ty>` that vanilla must REJECT:
/// `DamageCommand.damage` throws `commands.damage.invulnerable` ("Target is
/// invulnerable to the given damage type") when `hurtServer` returns false.
pub(super) async fn damage_rejected(b: &Backend, op: &Client, target: &str, amount: f32, ty: &str) {
    op_command(
        b,
        op,
        &format!("damage {target} {amount} minecraft:{ty}"),
        "Target is invulnerable to the given damage type",
        "commands.damage.invulnerable",
    )
    .await;
}

/// `/gamemode <mode> <name>`: console on stock; on SmolMC the
/// implementation's game-mode fixture (`Service::set_game_mode`).
pub(super) async fn game_mode(b: &Backend, c: &Client, name: &str, mode: &str, id: u8) {
    match b {
        Backend::Stock(s) => s.gamemode(mode, name).await,
        Backend::SmolMc(s) => s.fixture_game_mode(c, id).await,
    }
    b.tick_bulk(2).await;
    assert_eq!(
        c.st().game_mode,
        Some(id as i8),
        "PRECONDITION: game mode {mode} synced"
    );
}

/// Entity data `index` of `id` as last synced to `observer`.
pub(super) fn meta_of(observer: &Client, id: i32, index: u8) -> Option<MetaValue> {
    observer
        .st()
        .entities
        .get(&id)
        .and_then(|e| e.meta.get(&index).cloned())
}
