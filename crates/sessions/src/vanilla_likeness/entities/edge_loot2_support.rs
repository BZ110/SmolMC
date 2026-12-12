//! `edge_loot2` shared scenario helpers: the charged-sword kill driver, the
//! per-round sword-kill distribution helper, the portable enchanted-item
//! equip path and the small readers the baby/wool scenarios need.
//!
//! Every helper is SETUP or OBSERVATION only — the behaviour under test
//! (loot-table evaluation) happens inside the servers and is asserted by
//! `edge_loot2_scenarios.rs` against the `edge_loot2_rows.rs` oracle.
//!
//! Expected values come only from `unz/net/minecraft/**` and
//! `unz/data/minecraft/**`; the citations live with each scenario.
//!
//! Status: Awaiting validation.

use super::edge_drops_support::{clear, place};
use super::edge_spawn_support::{OP, entity_events, ok, pairing_value, step_until, summon};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event};
use crate::vanilla_likeness::vanilla;

/// Attack-charge ticks before every swing: 26.3 scales melee damage by
/// `baseDamageScaleFactor() = 0.2 + scale^2 * 0.8` with
/// `scale = clamp((attackStrengthTicker + 0.5) / delay, 0, 1)`
/// (`unz/net/minecraft/world/entity/player/Player.java:1168-1171,1801-1803`;
/// the ticker increments per player tick, `Player.java:267`, and resets after
/// each swing, `Player.java:928,1815-1822`). A diamond sword (7.0 full
/// damage) needs ticker >= 12; 40 is the proven value from
/// `combat/mod.rs:72` (`CHARGE`) used by the dual-backend `edge_death_falls`
/// witnesses.
pub(super) const CHARGE: u64 = 40;

/// Deterministic spread grid at least 8 blocks from the rig `HOME`
/// (`[0.5, 64, 0.5]`): rows z in {-10.5, -8.5, 8.5, 10.5} x 12 columns
/// x = -9.5 + 2i. Two blocks of spacing keep the loot item entities of
/// successive kills apart (no `ItemEntity` merging), and the rows keep every
/// drop outside the player's pickup area
/// (`Player.aiStep`, `unz/.../world/entity/player/Player.java:459-484`:
/// bounding box inflated by (1.0, 0.5, 1.0)).
pub(super) fn spread_positions(n: usize) -> Vec<[f64; 3]> {
    let rows = [-10.5_f64, -8.5, 8.5, 10.5];
    (0..n)
        .map(|i| {
            let row = rows[i / 12];
            let x = -9.5 + 2.0 * (i % 12) as f64;
            [x, 64.0, row]
        })
        .collect()
}

/// `/give <name> minecraft:<item>[enchantments={"minecraft:<e>":<l>,...}] 1`
/// then an authoritative read-back of menu slot 36: the stack must be the
/// exact item carrying exactly the exact (registry id, level) pairs.
///
/// Portable equip path (the `edge_fish2_support::equip_enchanted_rod`
/// pattern): `/item replace`'s target argument is unusable on SmolMC
/// (ENT-edge_fish2-03: its handler resolves `ctx.entities("targets")`,
/// `commands/combat.rs:281`, while vanilla names the argument `target`,
/// `server/commands/item/ItemCommands.java:64`), `/give` uses the vanilla
/// `targets` argument (`GiveCommand.java:40`) and parses the component list
/// (`commands/item_arg.rs:404`), replying `commands.give.success.single`.
pub(super) async fn equip_enchanted(
    b: &Backend,
    c: &Client,
    name: &str,
    item: &str,
    enchs: &[(&str, i32)],
) {
    clear(b, c, name).await;
    let parts: Vec<String> = enchs
        .iter()
        .map(|(n, l)| format!("\"minecraft:{n}\":{l}"))
        .collect();
    let spec = format!("{item}[enchantments={{{}}}]", parts.join(","));
    ok(
        b,
        c,
        &format!("give {name} minecraft:{spec} 1"),
        "commands.give.success.single",
    )
    .await;
    b.refresh_inventory(c).await;
    let want_ids: Vec<i32> = enchs
        .iter()
        .map(|(n, _)| {
            c.st()
                .registry_index("minecraft:enchantment", &format!("minecraft:{n}"))
                .unwrap_or_else(|| panic!("synced minecraft:enchantment registry lacks {n}"))
        })
        .collect();
    let (got_name, mut got_ench): (String, Vec<(i32, i32)>) = {
        let st = c.st();
        let stack = st.inventory.get(36).cloned().unwrap_or_default();
        (
            stack.name().to_string(),
            stack
                .components
                .iter()
                .filter_map(|(id, comp)| match comp {
                    crate::vanilla_likeness::harness::packets::Component::Enchantments(e)
                        if *id == vanilla::component_id("enchantments") =>
                    {
                        Some(e.clone())
                    }
                    _ => None,
                })
                .flatten()
                .collect(),
        )
    };
    let mut want: Vec<(i32, i32)> = want_ids
        .iter()
        .copied()
        .zip(enchs.iter().map(|(_, l)| *l))
        .collect();
    // Order-insensitive: the servers may sync the enchantment list in any
    // order (observed: stock emits looting before sharpness; the /give input
    // order is sharpness first). The SET of (id, level) pairs is the contract.
    want.sort();
    got_ench.sort();
    assert!(
        got_name == item && got_ench == want,
        "PRECONDITION: slot 36 must hold {item} with enchantments {want:?}; \
         got {got_name} {got_ench:?}"
    );
    // Select the hotbar-0 slot so the sword is the held item for the attack
    // (the selection itself resets the attack charge — every scenario charges
    // AFTER equipping).
    c.send(out::set_carried_item(0));
    b.quiet().await;
}

/// Move the player to `target` in hops of at most 8 blocks. SmolMC's inbound
/// movement validation rejects a single-packet move beyond 10 blocks from
/// the tick-start position (non-flying `limit = 100` squared,
/// `unz/.../ServerGamePacketListenerImpl.handleMovePlayer` as implemented by
/// `crates/sessions/src/movecheck.rs:178-191` -> `Verdict::Reject` teleports
/// the player back), while `first_good` re-advances every tick
/// (`movecheck.rs:114-117`), so successive hops are each measured from the
/// previous position. A rejected hop is silent (the player stays put) — the
/// ≤ 8-block margin keeps every hop well inside the limit.
pub(super) async fn approach(b: &Backend, a: &Client, target: [f64; 3]) {
    const HOP: f64 = 8.0;
    let mut from = a.st().position.unwrap_or([0.5, 64.0, 0.5]);
    for _ in 0..8 {
        let dx = target[0] - from[0];
        let dz = target[2] - from[2];
        let d = dx.hypot(dz);
        if d <= 0.25 {
            return;
        }
        let next = if d <= HOP {
            target
        } else {
            [from[0] + dx * HOP / d, from[1], from[2] + dz * HOP / d]
        };
        place(b, a, OP, next).await;
        from = next;
    }
}

/// The tracked position of `id`, read without holding the state guard.
fn tracked_pos(a: &Client, id: i32) -> Option<[f64; 3]> {
    let st = a.st();
    st.entities.get(&id).map(|e| e.pos)
}

/// One fully-charged melee strike at `id` from 1.0 block west of it, then a
/// short settle; returns the mark taken just before the attack packet. The
/// approach is hop-based (`approach`) and REPEATED AFTER the charge: SmolMC
/// ignores NoAI so the victim wanders during the 40 charge ticks, and stock's
/// attack buffer is only 3.0 blocks
/// (`ServerGamePacketListenerImpl.handleAttack`, the
/// `loot_xp_matrix::kill_with_sword` re-approach rationale).
async fn charged_strike(b: &Backend, a: &Client, id: i32) -> usize {
    let p = tracked_pos(a, id).unwrap_or_else(|| {
        panic!(
            "PRECONDITION: mob #{id} is tracked; its position is needed to stand \
             within the attack reach (ServerGamePacketListenerImpl handleAttack \
             range check)"
        )
    });
    // Approach along the PLAYER's current y, never the victim's: a strike
    // knocks the victim airborne (`directed_knockback`,
    // `replication/mobs.rs:641-649`), and chasing its y would leave the
    // player mid-air with a false on-ground report, destabilising the
    // inbound movement validation (`movecheck.rs`) for the following rounds.
    // The rig player starts grounded (setup HOME y), so the y stays the
    // ground plane for the whole scenario.
    let py = a.st().position.map_or(p[1], |pp| pp[1]);
    approach(b, a, [p[0] - 1.0, py, p[2]]).await;
    b.tick_bulk(CHARGE).await;
    if let Some(p2) = tracked_pos(a, id) {
        let py2 = a.st().position.map_or(p2[1], |pp| pp[1]);
        approach(b, a, [p2[0] - 1.0, py2, p2[2]]).await;
    }
    let m = a.mark();
    a.send_all(vec![out::attack(id), out::client_tick_end()]);
    b.tick(2).await;
    m
}

/// True when `ev` holds the death EntityEvent (byte 3) of `id`.
fn died(ev: &[Event], id: i32) -> bool {
    entity_events(ev, id).iter().any(|(_, e)| *e == 3)
}

/// Charged-sword kill loop: strikes until the death EntityEvent arrives
/// (bounded by `max_hits`), re-placing and re-charging before every swing
/// (knockback moves the victim; the attack ticker resets per swing).
/// Panics when the victim survives the bounded window (the scenarios need
/// the player kill to land).
pub(super) async fn sword_kill(b: &Backend, a: &Client, id: i32, max_hits: u32) {
    // The death check uses a MONOTONIC window from the FIRST strike, and a
    // final settle re-check: the death EntityEvent can land a few ticks after
    // the killing blow, and the corpse leaves tracking +1 s after death
    // (`replication/mobs.rs:735` death_at = now + 1s) — a per-strike narrow
    // window would otherwise call a landed kill a survival. The contract is
    // unchanged: the window must contain THIS victim's death event.
    let first = a.mark();
    for _ in 1..=max_hits {
        if tracked_pos(a, id).is_none() {
            // Left tracking (died and despawned, or tracking churn): the
            // wide re-check below decides.
            break;
        }
        charged_strike(b, a, id).await;
        let st = a.st();
        if died(&st.events[first..], id) {
            return;
        }
    }
    b.tick(6).await;
    let died_now = {
        let st = a.st();
        died(&st.events[first..], id)
    };
    if died_now {
        return;
    }
    let still = tracked_pos(a, id).is_some();
    panic!(
        "PRECONDITION: mob #{id} did not die within {max_hits} charged strikes (still tracked: {still}); the loot contract under test needs the player kill to land (LivingEntity.die, LivingEntity.java:1581-1618)"
    );
}

/// Waits (tick-bounded) until every summoned `ids` shows its death
/// EntityEvent, then settles 3 ticks so the same-tick loot AddEntity packets
/// are pumped, and returns the events since `mark`.
pub(super) async fn await_batch_deaths(
    b: &Backend,
    a: &Client,
    mark: usize,
    ids: &[i32],
    what: &str,
) -> Vec<Event> {
    step_until(b, a, mark, 20, &format!("all {what} deaths"), |ev| {
        ids.iter().all(|id| died(ev, *id))
    })
    .await;
    b.tick(3).await;
    a.events_since(mark)
}

/// `/kill @e[type=minecraft:<kind>]` with the exact vanilla reply
/// (`KillCommand.java:33-45` -> `CommandResponseTracker`: single vs multiple
/// by victim count), returning the events since the command mark.
/// NOTE: the `@e[type=<mob>]` argument is a KNOWN MISSING path on SmolMC
/// (ENT-edge_sync-02 / ENT-edge_drops-02: `argument.entity.notfound.entity`);
/// only the stock side of a dual can reach it — the sword-kill batch below is
/// the portable vehicle where the count contract itself must be witnessed.
pub(super) async fn kill_all(b: &Backend, a: &Client, kind: &str, count: usize) -> Vec<Event> {
    let key = if count == 1 {
        "commands.kill.success.single"
    } else {
        "commands.kill.success.multiple"
    };
    let mark = a.mark();
    ok(b, a, &format!("kill @e[type=minecraft:{kind}]"), key).await;
    a.events_since(mark)
}

/// The portable kill batch: per-position ROUNDS — summon one NoAI victim at
/// `positions[i]`, charged `sword_kill` it, settle, and capture ONE event
/// window for that round only. Works on BOTH backends (the `@e[type=...]`
/// selector path is a KNOWN MISSING SmolMC branch, ENT-edge_sync-02/
/// ENT-edge_drops-02). Per-round windows make attribution POSITION-
/// INDEPENDENT: SmolMC ignores NoAI (its summon handler parses no NBT), so a
/// victim can wander before it dies, while each round bounds the victim's
/// lifetime to ~90 ticks and `charged_strike` re-reads the tracked position
/// before every swing. Returns one window per position, in order.
pub(super) async fn sword_kill_rounds(
    b: &Backend,
    a: &Client,
    kind: &str,
    positions: &[[f64; 3]],
    max_hits: u32,
) -> Vec<Vec<Event>> {
    let mut rounds = Vec::with_capacity(positions.len());
    for p in positions {
        let m = a.mark();
        let s = summon(b, a, kind, *p, "{NoAI:1b}").await;
        sword_kill(b, a, s.id, max_hits).await;
        b.tick(3).await;
        rounds.push(a.events_since(m));
    }
    rounds
}

/// The baby-flag pairing value (metadata index 16, the baby accessor after
/// Entity's eight base accessors — the same index
/// `edge_spawn_nbt::age_and_baby_tags` reads) must be the byte `1`; a
/// missing value means the adult default.
pub(super) fn assert_baby(ev: &[Event], id: i32, what: &str) {
    let v = pairing_value(ev, id, 16);
    // Vanilla encodes the baby flag (a BOOLEAN data accessor) as `Bool(true)`
    // (observed on stock); `Byte(1)` is accepted defensively for the two
    // encodings. SmolMC never writes index 16 (its mob metadata carries only
    // index 9 health, 0 shared flags, 10/11 particles — `pvp::metadata`,
    // `protocol-777/src/pvp.rs:428-436`), so the SmolMC side reads None and
    // stays a designed red.
    let ok = matches!(v, Some(MetaValue::Bool(true)) | Some(MetaValue::Byte(1)));
    assert!(
        ok,
        "PRECONDITION: {what} #{id} must pair with the baby flag (index 16 = \
         true); got {v:?} — without it the drop-gate under test is vacuous \
         (LivingEntity.shouldDropLoot/shouldDropExperience = !isBaby(), \
         LivingEntity.java:588-594)"
    );
}

/// Sheep wool-colour metadata (index 18, the `sheep_coat` sync byte read by
/// `sheep_dye_matrix::wool`): 0 = white unsheared default, the DyeColor id
/// after dyeing (`world/item/DyeColor.java:33`).
pub(super) fn wool_meta(c: &Client, id: i32) -> i8 {
    let st = c.st();
    let e = st.entities.get(&id).expect("PRECONDITION tracked sheep");
    assert_eq!(
        e.kind,
        vanilla::entity_type("sheep"),
        "PRECONDITION sheep type"
    );
    match e.meta.get(&18) {
        Some(MetaValue::Byte(v)) => *v,
        None => 0,
        v => panic!("PRECONDITION sheep wool metadata byte: {v:?}"),
    }
}

/// Count of `experience_orb` AddEntity in `ev` (`LivingEntity.dropExperience`
/// -> `ExperienceOrb.award`, LivingEntity.java:1663-1668).
pub(super) fn orb_count(ev: &[Event]) -> usize {
    ev.iter()
        .filter(|e| {
            matches!(
                e.pkt,
                Cb::AddEntity {
                    kind, ..
                } if kind == vanilla::entity_type("experience_orb")
            )
        })
        .count()
}

/// Total experience orbs in `ev`: the sum of the orb VALUE metadata. An orb
/// rides its value at metadata index 8 (ExperienceOrb extends Entity, whose
/// eight base accessors end at 7 — the observed wire value sits there, e.g.
/// `(8, Int(7))`). `ExperienceOrb.awardWithDirection` splits a reward into
/// several orbs (`ExperienceOrb.java:210-219`, thresholds at `:357-359`),
/// so the SUM is the merge-invariant contract value.
pub(super) fn orb_xp_total(ev: &[Event]) -> i32 {
    let mut total = 0i32;
    for e in ev {
        if let Cb::AddEntity { id, kind, .. } = &e.pkt {
            if *kind == vanilla::entity_type("experience_orb") {
                match pairing_value(ev, *id, 8) {
                    Some(MetaValue::Int(v)) => total += v,
                    Some(other) => panic!("PRECONDITION experience orb value metadata: {other:?}"),
                    None => panic!(
                        "PRECONDITION experience orb #{id} has no value metadata in the window"
                    ),
                }
            }
        }
    }
    total
}

/// Count of item AddEntity of ANY kind in `ev` — the zero-drop negatives.
pub(super) fn item_count(ev: &[Event]) -> usize {
    ev.iter()
        .filter(|e| {
            matches!(
                e.pkt,
                Cb::AddEntity {
                    kind, ..
                } if kind == vanilla::entity_type("item")
            )
        })
        .count()
}
