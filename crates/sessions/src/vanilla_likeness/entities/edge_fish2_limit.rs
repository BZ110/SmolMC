//! The per-angler bobber limit (scout row E4's open question, resolved from
//! source) and its lifecycle interactions (Awaiting validation).
//!
//! RESOLUTION of the scout's open question — the limit rule, traced in
//! `unz/`:
//! - `world/entity/player/Player.java:174`: `public @Nullable FishingHook
//!   fishing;` — one hook reference PER PLAYER.
//! - `world/item/FishingRodItem.java:27-36` `use`: `if (player.fishing !=
//!   null)` the use takes the RETRIEVE branch (`player.fishing.retrieve(...)`,
//!   wear, `entity.fishing_bobber.retrieve` sound) and spawns NOTHING; only
//!   the `else` branch casts (`:36-48`, `Projectile.spawnProjectile(new
//!   FishingHook(player, level, luck, lureSpeed), ...)`).
//! - `world/entity/projectile/FishingHook.java:547-559`: `setOwner` ->
//!   `updateOwnerInfo(this)` -> `owner.fishing = hook`; `remove` /
//!   `onClientRemoval` (`:536-544`) -> `updateOwnerInfo(null)` ->
//!   `owner.fishing = null`. So the reference is installed at spawn and
//!   cleared at removal (retrieve, discard by `shouldStopFishing`
//!   `:260-274`, or the owner-null discard `:161-162`).
//! - `world/entity/projectile/Projectile.java:250-260` `spawnProjectile`:
//!   `addFreshEntity` with NO count check — vanilla has no global bobber cap;
//!   the limit is exactly ONE ACTIVE HOOK PER ANGLER, and after the hook is
//!   gone the next rod use casts a fresh one.
//!
//! Already covered elsewhere and NOT repeated: the discard gates themselves
//! (`fishing.rs::hook_is_discarded_when_neither_hand_holds_a_rod`,
//! `fishing_deep.rs::bobber_is_discarded_when_angler_moves_past_32_blocks`),
//! retrieve wear values (`fishing.rs::retrieve_empty_hook` 0/2,
//! `fishing_deep.rs` wear 1), cast geometry and sounds (`fishing.rs`).
//! These tests add the LIMIT dimension: second-use-retrieves, per-player
//! scoping between two anglers, and recast-after-clear.

use super::edge_drops_support::dual;
use super::edge_drops_support::{SPAWN, added, op_player};
use super::edge_fish2_support::{cast_rod, is_named_sound, rod_damage};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::{Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// VANILLA: `FishingRodItem.use:27-36` — with `player.fishing != null` the
///   rod use calls `FishingHook.retrieve` and NEVER spawns a second hook;
///   `FishingHook.updateOwnerInfo:552-559` + `remove:536-539` keep the
///   reference installed until the hook is discarded, so the very next use
///   (after the retrieve removed it) casts again.
///   `FishingHook.retrieve:457-504`: an airborne hook with no entity and no
///   bite returns damage 0 (`:461` dmg = 0, `:495-496` onGround override not
///   taken, `:499` discard).
/// PATH: handleUseItem -> FishingRodItem.use -> retrieve branch -> discard ->
///   RemoveEntities; next use -> cast branch -> Projectile.spawnProjectile ->
///   AddEntity.
/// EXPECT: cast at pitch 0 (airborne); a second use within 3 ticks produces
///   NO fishing_bobber AddEntity, removes the first hook, plays
///   `entity.fishing_bobber.retrieve`, and leaves rod damage at 0; a third
///   use spawns exactly one NEW bobber with a different entity id.
/// WHY: one hook per angler (`Player.fishing`), cleared on removal; the
///   airborne empty retrieve damage is exactly 0 (FishingHook.java:461,493).
/// DETECTS: a second simultaneous bobber per player, a retrieve that fails
///   to clear `player.fishing` (no recast), or unconditional retrieve wear.
/// LIMITS: dry terrain, single angler, no water (the bite machine is out of
///   scope here); the airborne precondition holds because pitch-0 flight
///   covers ~1.1 blocks/tick horizontally and falls only ~0.03/tick^2
///   (FishingHook.java:70 GRAVITY, :242-244).
async fn second_use_retrieves_instead_of_casting(b: &Backend) {
    let a = op_player(b, "LimitAngler", SPAWN).await;
    b.freeze().await;
    super::edge_drops_support::inventory(b, &a, "LimitAngler", &[(0, "fishing_rod", 1)]).await;

    // Cast #1: airborne bobber.
    let (_spawn_tick, hook_a) = cast_rod(b, &a, 1, 0.0).await;
    let tracked = {
        let st = a.st();
        st.entities.contains_key(&hook_a)
    };
    assert!(tracked, "the cast bobber #{hook_a} must be tracked");

    // Second use while the hook lives: retrieve, not cast.
    let mark = a.mark();
    a.send(out::use_item(0, 2, 0.0, 0.0));
    b.quiet().await;
    b.tick(3).await;
    let ev = a.events_since(mark);
    let spawns = added(&ev, vanilla::entity_type("fishing_bobber"));
    assert!(
        spawns.is_empty(),
        "a rod use while `player.fishing != null` must NOT spawn a second bobber \
         (FishingRodItem.java:27-36 retrieve branch):\n{}",
        fmt_events(&ev)
    );
    assert!(
        super::edge_drops_support::removed_at(&ev, hook_a).is_some(),
        "the retrieve must discard the first hook (FishingHook.java:499):\n{}",
        fmt_events(&ev)
    );
    assert!(
        ev.iter()
            .any(|e| is_named_sound(e, "entity.fishing_bobber.retrieve")),
        "the retrieve branch plays entity.fishing_bobber.retrieve \
         (FishingRodItem.java:34):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        rod_damage(&a),
        0,
        "an airborne hook with no bite retrieves with damage 0 \
         (FishingHook.java:461,493-497)"
    );

    // Third use: the reference was cleared on removal, so a fresh cast.
    let mark = a.mark();
    a.send(out::use_item(0, 3, 0.0, 0.0));
    b.quiet().await;
    b.tick(2).await;
    let ev = a.events_since(mark);
    let spawns = added(&ev, vanilla::entity_type("fishing_bobber"));
    assert_eq!(
        spawns.len(),
        1,
        "after the retrieve cleared `player.fishing` the next use must cast \
         exactly one new bobber (FishingRodItem.java:36-44):\n{}",
        fmt_events(&ev)
    );
    assert_ne!(
        spawns[0].1, hook_a,
        "the recast bobber must be a new entity, not the retrieved #{hook_a}"
    );
    a.assert_healthy();
}

/// VANILLA: the limit is per-player: `Player.fishing` is a field of each
///   `Player` (`Player.java:174`), `FishingRodItem.use:27` consults only the
///   USING player's reference, and `Projectile.spawnProjectile:250-260` has
///   no global cap — two anglers each hold one hook at the same time, and
///   one angler's retrieve touches only their own hook.
/// PATH: A.use -> A.fishing.retrieve -> discard(A's hook); B's hook keeps
///   ticking (`FishingHook.tick:156-258`, `shouldStopFishing` passes for B).
/// EXPECT: A and B (2.5 blocks apart) each cast one bobber; both exist at
///   once; A's second use removes ONLY A's hook (B's hook stays tracked and
///   B's rod takes no damage); A can then cast again.
/// WHY: per-player field, per-player retrieve; no cross-player removal path
///   exists in `FishingHook`/`FishingRodItem`.
/// DETECTS: a global one-bobber-per-world limit, or a retrieve that removes
///   every bobber instead of the owner's.
/// LIMITS: dry terrain, pitch-0 airborne casts (retrieve damage 0 on both
///   backends, so no wear confound); both anglers hold their rod and stay
///   within 32 blocks the whole time (`FishingHook.java:267`).
async fn two_anglers_each_hold_one_hook(b: &Backend) {
    let a = op_player(b, "AnglerA", SPAWN).await;
    let c = op_player(b, "AnglerB", [2.5, 64.0, 0.5]).await;
    b.freeze().await;
    super::edge_drops_support::inventory(b, &a, "AnglerA", &[(0, "fishing_rod", 1)]).await;
    super::edge_drops_support::inventory(b, &c, "AnglerB", &[(0, "fishing_rod", 1)]).await;

    let (_ta, hook_a) = cast_rod(b, &a, 1, 0.0).await;
    let (_tb, hook_b) = cast_rod(b, &c, 1, 0.0).await;
    assert_ne!(hook_a, hook_b, "two distinct bobbers");
    {
        let st = a.st();
        assert!(
            st.entities.contains_key(&hook_a) && st.entities.contains_key(&hook_b),
            "both bobbers must coexist (vanilla has no global cap): A sees {}/{}",
            st.entities.contains_key(&hook_a),
            st.entities.contains_key(&hook_b)
        );
    }

    // A reels in: only A's hook goes.
    let mark = a.mark();
    a.send(out::use_item(0, 2, 0.0, 0.0));
    b.quiet().await;
    b.tick(3).await;
    let ev = a.events_since(mark);
    assert!(
        super::edge_drops_support::removed_at(&ev, hook_a).is_some(),
        "A's retrieve removes A's own hook:\n{}",
        fmt_events(&ev)
    );
    assert!(
        super::edge_drops_support::removed_at(&ev, hook_b).is_none(),
        "B's hook must survive A's retrieve (the limit is per-player, \
         Player.java:174):\n{}",
        fmt_events(&ev)
    );
    assert!(
        added(&ev, vanilla::entity_type("fishing_bobber")).is_empty(),
        "A's retrieve spawns nothing:\n{}",
        fmt_events(&ev)
    );
    {
        let st = a.st();
        assert!(
            st.entities.contains_key(&hook_b),
            "B's hook #{hook_b} is still tracked after A's retrieve"
        );
    }
    assert_eq!(rod_damage(&c), 0, "B never used the rod");

    // A casts again — the cleared reference allows it.
    let mark = a.mark();
    a.send(out::use_item(0, 3, 0.0, 0.0));
    b.quiet().await;
    b.tick(2).await;
    let ev = a.events_since(mark);
    let spawns = added(&ev, vanilla::entity_type("fishing_bobber"));
    assert_eq!(
        spawns.len(),
        1,
        "A recasts after the retrieve cleared `player.fishing`:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
    c.assert_healthy();
}

/// VANILLA: `FishingHook.shouldStopFishing:260-274` discards the hook when
///   neither hand holds a rod; `remove:536-539` -> `updateOwnerInfo(null)` ->
///   `Player.fishing = null` (`FishingHook.java:552-559`, `Player.java:174`).
///   The next rod use therefore takes the CAST branch
///   (`FishingRodItem.java:27,36-44`).
/// PATH: cast -> set_carried_item(non-rod) -> hook tick -> shouldStopFishing
///   -> discard -> RemoveEntities; select rod -> use -> AddEntity.
/// EXPECT: after the hand switch discards the bobber, selecting the rod and
///   using it spawns exactly one NEW bobber (different id).
/// WHY: the limit reference is cleared on every removal path, not only on
///   retrieve.
/// DETECTS: a stale `player.fishing` after a discard (the recast would
///   silently retrieve a dead hook and spawn nothing), or a bobber surviving
///   the hand switch.
/// LIMITS: the discard-on-switch mechanic itself is already covered by
///   `fishing.rs::select_away_from_rod`; this test adds only the
///   recast-after-discard lifecycle step.
async fn recast_after_rod_switch_discard_spawns_fresh_hook(b: &Backend) {
    let a = op_player(b, "SwitchAngler", SPAWN).await;
    b.freeze().await;
    super::edge_drops_support::inventory(
        b,
        &a,
        "SwitchAngler",
        &[(0, "fishing_rod", 1), (1, "stone", 1)],
    )
    .await;

    let (_t, hook_a) = cast_rod(b, &a, 1, 80.0).await;
    b.tick(3).await;
    {
        let st = a.st();
        assert!(
            st.entities.contains_key(&hook_a),
            "the cast bobber #{hook_a} is tracked before the switch"
        );
    }

    // Switch to the stone: shouldStopFishing discards the hook next tick.
    let mark = a.mark();
    a.send(out::set_carried_item(1));
    b.quiet().await;
    b.tick(3).await;
    let ev = a.events_since(mark);
    assert!(
        super::edge_drops_support::removed_at(&ev, hook_a).is_some(),
        "the hand switch discards the bobber (FishingHook.java:260-274):\n{}",
        fmt_events(&ev)
    );

    // Select the rod again and cast: the cleared reference allows a fresh hook.
    a.send(out::set_carried_item(0));
    b.quiet().await;
    b.tick(1).await;
    let mark = a.mark();
    a.send(out::use_item(0, 2, 0.0, 80.0));
    b.quiet().await;
    b.tick(2).await;
    let ev = a.events_since(mark);
    let spawns = added(&ev, vanilla::entity_type("fishing_bobber"));
    assert_eq!(
        spawns.len(),
        1,
        "after the discard cleared `player.fishing`, the next rod use must \
         cast a fresh bobber (FishingRodItem.java:27,36-44):\n{}",
        fmt_events(&ev)
    );
    assert_ne!(
        spawns[0].1, hook_a,
        "a new entity, not the discarded #{hook_a}"
    );
    a.assert_healthy();
}

dual! {
    limit_second_use_retrieves_instead_of_casting / stock_limit_second_use_retrieves_instead_of_casting => second_use_retrieves_instead_of_casting();
    limit_two_anglers_each_hold_one_hook / stock_limit_two_anglers_each_hold_one_hook => two_anglers_each_hold_one_hook();
    limit_recast_after_rod_switch_discard_spawns_fresh_hook / stock_limit_recast_after_rod_switch_discard_spawns_fresh_hook => recast_after_rod_switch_discard_spawns_fresh_hook();
}
