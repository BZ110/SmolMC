//! Loyalty tridents returning to their thrower after hitting a player
//! (standing still, retreating, or through water), a trident without
//! Loyalty staying put, and a Loyalty trident whose owner turned spectator.
//! Awaiting independent validation.

use super::edge_proj_support::{
    TARGET, draw_release, exact_off, exact_on, last_meta, relocate, removed,
};
use super::edge_proj2_support::*;
use super::pvp_layers::{equip_enchantment, prepare};
use super::pvp_support::{added, send_exact, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// The target stands four blocks past `B_POS`, so the return path is long
/// enough to separate the Loyalty levels.
const FAR: [f64; 3] = [6.5, 64.0, 0.5];
/// `ThrownTrident.ID_LOYALTY`: Entity 0-7, AbstractArrow ID_FLAGS 8,
/// PIERCE_LEVEL 9, IN_GROUND 10, then ID_LOYALTY 11.
const ID_LOYALTY: u8 = 11;

fn sound_bounds(lo: [f64; 3], hi: [f64; 3]) -> ([i32; 3], [i32; 3]) {
    (sound_pos(lo), sound_pos(hi))
}

/// VANILLA: projectile/arrow/ThrownTrident.java constructor (`ID_LOYALTY` =
///   `EnchantmentHelper.getTridentReturnToOwnerAcceleration`, from
///   data/minecraft/enchantment/loyalty.json `trident_return_acceleration`
///   add linear base 1, +1 per level), `onHitEntity` (8 damage,
///   `dealtDamage = true`, deflect REVERSE (0.02, 0.2, 0.02)), `tick`
///   (`loyalty > 0 && dealtDamage && owner != null` and the owner is an
///   acceptable return owner: `setNoPhysics(true)`, y nudged by
///   `vec.y * 0.015 * loyalty`, motion `motion * 0.95 + normalize(vec) *
///   0.05 * loyalty`, `TRIDENT_RETURN` at volume 10, pitch 1 on the first
///   return tick only), `tryPickup` (no physics and owned by the player:
///   inventory add), `playerTouch` (owner only); AbstractArrow.tick (no
///   physics: move, inertia 0.99F, no gravity), `playerTouch` (in ground
///   or no physics, `shakeTime <= 0`: `take(this, 1)`, discard);
///   Player.aiStep (pickup area inflate(1, 0.5, 1)); TridentItem.
///   releaseUsing (`hurtWithoutBreaking(1)` before the throw, power 2.5,
///   uncertainty 1); Entity.getSoundSource (NEUTRAL);
///   Inventory.add (first free slot: the emptied hotbar slot 0).
/// PATH: exact driver; the thrower at A_POS throws along +x at a target at
///   x 6.5 after a 15-tick charge; the trident hits on its 3rd tick.
/// EXPECT: the spawn data carries ID_LOYALTY = level; the target takes 8
///   (health 12) on trident tick 3; exactly one item.trident.return sound
///   on tick 4 (NEUTRAL, volume 10, pitch 1, at the ported position
///   bounds); the thrower gets TakeItem (trident, thrower, 1) and the
///   trident is removed exactly on the ported pickup tick, never earlier;
///   the trident is back in hotbar slot 0 with damage 1. Without Loyalty:
///   no return sound, no TakeItem and the trident is not removed within the
///   Loyalty I window.
/// WHY: `edge_proj2_support::trident_bounds` ports the throw and the return
///   for a 9x9x9 grid of spread outcomes and asserts that the hit tick and
///   the pickup tick are the same for all of them.
/// DETECTS: Loyalty ignored or applied at a fixed speed, returning before
///   the hit, a missing or repeated return sound, a pickup that waits for
///   the trident to land, wrong slot or durability of the returned trident.
/// LIMITS: survival thrower that stays put; dry weather.
async fn loyalty(b: &Backend, level: i32) {
    loyalty_in(b, level, Env::Dry).await;
}

/// Where the returning trident flies.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Env {
    /// Open air, owner standing still (`loyalty`).
    Dry,
    /// A sealed water tunnel on the flight line (`water_tunnel`).
    Water,
    /// The owner retreats along `retreat_at` while the trident returns.
    Retreat,
}

/// Owner retreat per tick (x, z) and number of steps, starting with the
/// position packet handled before trident tick 4 (the first return tick).
const RETREAT: [f64; 2] = [-0.3, 0.3];
const RETREAT_STEPS: u32 = 10;

/// The owner's feet during trident tick `k` for `Env::Retreat`.
fn retreat_at(k: u32) -> [f64; 3] {
    let j = f64::from(k.saturating_sub(3).min(RETREAT_STEPS));
    [
        A_POS[0] + RETREAT[0] * j,
        A_POS[1],
        A_POS[2] + RETREAT[1] * j,
    ]
}

impl Env {
    fn owner_at(self, k: u32) -> [f64; 3] {
        match self {
            Env::Retreat => retreat_at(k),
            Env::Dry | Env::Water => A_POS,
        }
    }
}

/// Water source cells of the tunnel (y 65 is the trident's flight height).
const WATER: [[i32; 3]; 2] = [[3, 65, 0], [4, 65, 0]];

/// `Entity.updateFluidHeightAndDoFluidPushing` for the trident's 0.5 box at
/// `pos` against `WATER`: the box deflated by 0.001 covers a water block
/// (`floor(min)..ceil(max)`) whose surface `y + 8/9F` (source, air above:
/// `FlowingFluid.getHeight` → `getOwnHeight` = amount / 9F) is at or
/// above the box bottom.
fn in_water(pos: [f64; 3]) -> bool {
    let min = [pos[0] - 0.25 + 0.001, pos[1] + 0.001, pos[2] - 0.25 + 0.001];
    let max = [
        pos[0] + 0.25 - 0.001,
        pos[1] + 0.5 - 0.001,
        pos[2] + 0.25 - 0.001,
    ];
    WATER.iter().any(|c| {
        (0..3).all(|i| f64::from(c[i]) < max[i] && f64::from(c[i] + 1) > min[i])
            && f64::from(c[1] as f32 + 8.0f32 / 9.0f32) >= min[1]
    })
}

/// VANILLA: FlowingFluid.spread/canHoldFluid (water never flows into
///   glass; `LightBlock` is a `SimpleWaterloggedBlock` whose
///   `canPlaceLiquid` accepts only `Fluids.WATER` (sources), so flowing
///   water cannot enter it; glass below stops the downward flow);
///   LightBlock.getShape (empty unless the context holds a light item:
///   arrows clip through it, `ClipContext.Block.COLLIDER`), water's
///   collision shape is empty for projectiles and `ClipContext.Fluid.NONE`
///   ignores it.
/// Builds a 2-block water tunnel on the trident's flight line (x 3..4,
///   y 65, z 0), closed by glass below and at the sides and by light
///   blocks at both ends, and checks it stayed put after two water tick
///   delays (`WaterFluid.getTickDelay` 5).
async fn water_tunnel(b: &Backend, observer: &Client) {
    for x in [3, 4] {
        b.set_block([x, 64, 0], "glass", &[]).await;
        for z in [-1, 1] {
            b.set_block([x, 65, z], "glass", &[]).await;
        }
    }
    for x in [2, 5] {
        b.set_block([x, 65, 0], "light", &[]).await;
    }
    for c in WATER {
        b.set_block(c, "water", &[]).await;
    }
    b.tick_bulk(12).await;
    for c in WATER {
        assert_eq!(
            observer.st().block(c),
            Some(vanilla::default_state("water")),
            "PRECONDITION water source at {c:?}"
        );
    }
    for x in [2, 5] {
        assert_eq!(
            observer.st().block([x, 65, 0]),
            Some(vanilla::default_state("light")),
            "PRECONDITION dry light block closing the tunnel at x {x}"
        );
        assert_eq!(
            observer.st().block([x, 64, 0]),
            Some(vanilla::default_state("air")),
            "PRECONDITION no water escaped below x {x}"
        );
    }
}

/// VANILLA (in addition to `loyalty`): ThrownTrident.getWaterInertia
///   (0.99F) equals AbstractArrow.getAirDrag (0.99F); AbstractArrow.tick
///   applies the water inertia before the move (the move uses the motion
///   captured at the start of the tick) and the air drag after it, so a
///   trident's flight and return are the same in water as in air (plain
///   arrows use 0.6F); `isInWater` comes from Entity.baseTick at the end of
///   each tick; zero fluid flow in the sealed tunnel (FlowingFluid.getFlow:
///   equal neighbour sources, empty-fluid neighbours with air below give
///   distance 0), so no fluid push. Player pickup, Loyalty steering:
///   ServerGamePacketListenerImpl.handlePlayerPositionChange (`absSnapTo`
///   the packet position before the next tick), `tickPlayer` (the owner's
///   own travel never moves it: `absSnapTo(firstGood...)`),
///   ThrownTrident.tick (`currentOwner.getEyePosition()` every tick),
///   Player.aiStep (pickup area from the current box).
/// PATH: as `loyalty`; Water: the tunnel is built before the throw, the
///   trident crosses it outbound and on the return; Retreat: from the
///   first return tick the owner sends one position packet per tick,
///   stepping (-0.3, 0, +0.3) ten times (to (-2.5, 64, 3.5)).
/// EXPECT: as `loyalty`, with the pickup tick ported for the owner's
///   position on every tick: Water returns on the same tick as dry air;
///   Retreat is picked up later than a standing owner would be (test
///   design asserts the two differ).
/// WHY: `trident_bounds_path` ports the return towards the owner's eye of
///   each tick over the 9x9x9 spread grid; the water case also checks that
///   every sample spends at least one return tick in the tunnel.
/// DETECTS: arrow water drag (0.6F) applied to tridents, fluid pushing in
///   still water, steering towards the throw position instead of the
///   owner, a pickup area that does not follow the owner.
async fn loyalty_in(b: &Backend, level: i32, env: Env) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "trident", 1)], &[]).await;
    if level > 0 {
        equip_enchantment(b, &a, "loyalty", level).await;
    }
    relocate(b, &d, TARGET, FAR, YAW_NEG_X).await;
    if env == Env::Water {
        water_tunnel(b, &a).await;
    }
    let bounds = trident_bounds_path(FAR, level, &|k| env.owner_at(k));
    match env {
        Env::Dry => {}
        Env::Water => {
            for n in spread_grid(super::edge_proj_support::SPREAD, 9) {
                let mut trace = Vec::new();
                let r = trident_run_path(n, FAR, level, 120, &|_| A_POS, Some(&mut trace));
                let wet = trace[r.hit_tick as usize..]
                    .iter()
                    .filter(|p| in_water(**p))
                    .count();
                assert!(
                    wet >= 1,
                    "test design: the returning trident never enters the tunnel for spread {n:?}"
                );
            }
        }
        Env::Retreat => {
            let standing = trident_bounds(FAR, level).pickup_tick;
            assert!(
                bounds.pickup_tick.is_some() && bounds.pickup_tick != standing,
                "test design: the retreat must change the pickup tick ({:?} vs {standing:?})",
                bounds.pickup_tick
            );
        }
    }
    let window = trident_bounds(FAR, 1)
        .pickup_tick
        .expect("Loyalty I returns") as u64;
    let horizon = bounds.pickup_tick.map_or(window + 5, |t| t as u64 + 3);
    let am = a.mark();
    exact_on(b).await;
    let flags = draw_release(b, &a, &d, 15, YAW_POS_X, 0.0).await;
    let ticks = if env == Env::Retreat {
        let mut per = Vec::new();
        for k in 1..=horizon as u32 {
            if (4..4 + RETREAT_STEPS).contains(&k) {
                let p = retreat_at(k);
                a.st().position = Some(p);
                send_exact(
                    b,
                    &a,
                    vec![
                        out::move_pos_rot(p, YAW_POS_X, 0.0, true),
                        out::client_tick_end(),
                    ],
                )
                .await;
            }
            let m = a.mark();
            ticks_exact(b, 1).await;
            settle_exact(b).await;
            per.push(a.events_since(m));
        }
        per
    } else {
        per_tick(b, &a, horizon).await
    };
    exact_off(b).await;
    assert_eq!(flags & 1, 1, "PRECONDITION trident in use before release");
    let ae = a.events_since(am);
    let thrown = added(&ae, "trident");
    assert_eq!(thrown.len(), 1, "one thrown trident:\n{}", quiet(&ae));
    let trident = thrown[0].0;
    if level > 0 {
        assert_eq!(
            last_meta(&ae, trident, ID_LOYALTY),
            Some(MetaValue::Byte(level as i8)),
            "ID_LOYALTY in the trident's data"
        );
    }
    let hit = ticks
        .iter()
        .position(|ev| !damage_events(ev, d.entity()).is_empty())
        .map(|i| i as u32 + 1);
    assert_eq!(
        hit,
        Some(bounds.hit_tick),
        "trident hits on its tick {}",
        bounds.hit_tick
    );
    assert_health(&d, 12.0, "trident deals 8");
    let returns: Vec<(usize, Snd)> = ticks
        .iter()
        .enumerate()
        .flat_map(|(i, ev)| {
            sounds(ev)
                .into_iter()
                .filter(|s| s.name == "item.trident.return")
                .map(move |s| (i + 1, s))
        })
        .collect();
    let takes_by_tick: Vec<(usize, (i32, i32))> = ticks
        .iter()
        .enumerate()
        .flat_map(|(i, ev)| takes(ev, trident).into_iter().map(move |t| (i + 1, t)))
        .collect();
    match bounds.pickup_tick {
        Some(pickup) => {
            assert_eq!(returns.len(), 1, "exactly one return sound: {returns:?}");
            let (tick, snd) = &returns[0];
            assert_eq!(
                *tick as u32,
                bounds.hit_tick + 1,
                "return sound on the first tick after the hit"
            );
            assert_eq!(
                (snd.source, snd.volume, snd.pitch),
                (SRC_NEUTRAL, 10.0, 1.0),
                "return sound NEUTRAL, volume 10, pitch 1"
            );
            let (lo, hi) = sound_bounds(bounds.sound_lo, bounds.sound_hi);
            for i in 0..3 {
                assert!(
                    snd.pos[i] >= lo[i] && snd.pos[i] <= hi[i],
                    "return sound position {:?} outside {lo:?}..{hi:?}",
                    snd.pos
                );
            }
            assert_eq!(
                takes_by_tick,
                vec![(pickup as usize, (a.entity(), 1))],
                "the owner takes the trident on tick {pickup} exactly"
            );
            let removed_at = ticks
                .iter()
                .position(|ev| removed(ev, trident))
                .map(|i| i as u32 + 1);
            assert_eq!(removed_at, Some(pickup), "trident removed when taken");
            b.refresh_inventory(&a).await;
            let st = a.st();
            let stack = &st.inventory[HOTBAR0];
            assert_eq!(
                (stack.name(), stack.damage().unwrap_or(0)),
                ("trident", 1),
                "returned trident in hotbar 0 with its throw wear: {}",
                stack.show()
            );
        }
        None => {
            assert!(returns.is_empty(), "no return without Loyalty: {returns:?}");
            assert!(
                takes_by_tick.is_empty(),
                "nobody takes a trident without Loyalty: {takes_by_tick:?}"
            );
            assert!(
                !ticks.iter().any(|ev| removed(ev, trident)),
                "the trident stays in the world"
            );
        }
    }
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: ThrownTrident.tick (`isAcceptibleReturnOwner`: a ServerPlayer
///   owner in spectator is not acceptable: with `pickup == ALLOWED`,
///   `spawnAtLocation(level, getPickupItem(), 0.1F)`, then `discard()`;
///   no return sound); Entity.spawnAtLocation (ItemEntity at `(x, y +
///   0.1F, z)`); ItemEntity DATA_ITEM (index 8); console commands run at
///   the end of a server tick (DedicatedServer.tickConnection), so the
///   mode change lands after the hit tick's level phase.
/// PATH: exact driver; Loyalty III throw at x 6.5 (hit on trident tick 3);
///   the thrower turns spectator at the end of tick 3.
/// EXPECT: on tick 4 the trident is removed without a return sound and an
///   item entity holding the trident appears at the hit point raised by
///   0.1 (ported bounds, 1e-6).
/// DETECTS: returning to a spectator, losing the trident, dropping it at
///   the owner instead of at the trident.
async fn spectator_owner(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "trident", 1)], &[]).await;
    equip_enchantment(b, &a, "loyalty", 3).await;
    relocate(b, &d, TARGET, FAR, YAW_NEG_X).await;
    let bounds = trident_bounds(FAR, 3);
    assert_eq!(bounds.hit_tick, 3, "test design: hit on tick 3");
    let am = a.mark();
    exact_on(b).await;
    let flags = draw_release(b, &a, &d, 15, YAW_POS_X, 0.0).await;
    ticks_exact(b, 2).await;
    match b {
        Backend::Stock(s) => {
            // Executes at the end of tick 3 and its reply marks that boundary.
            s.run(
                "gamemode spectator PvpAttacker",
                "Set PvpAttacker's game mode to",
            )
            .await;
        }
        Backend::SmolMc(s) => {
            s.tick(1).await;
            s.fixture_game_mode(&a, 3).await;
        }
    }
    let ticks = per_tick(b, &a, 3).await;
    exact_off(b).await;
    assert_eq!(flags & 1, 1, "PRECONDITION trident in use before release");
    let ae = a.events_since(am);
    let thrown = added(&ae, "trident");
    assert_eq!(thrown.len(), 1, "one thrown trident:\n{}", quiet(&ae));
    let trident = thrown[0].0;
    assert_health(
        &d,
        12.0,
        "PRECONDITION the trident hit before the mode change",
    );
    assert!(
        !has_sound(&ae, "item.trident.return"),
        "no return towards a spectator:\n{}",
        quiet(&ae)
    );
    let dump: String = ticks
        .iter()
        .enumerate()
        .map(|(i, ev)| format!("-- tick {}\n{}", i + 4, quiet(ev)))
        .collect();
    assert!(
        removed(&ticks[0], trident),
        "trident discarded on tick 4:\n{dump}"
    );
    let items: Vec<(i32, [f64; 3])> = ticks.iter().flat_map(|ev| added_at(ev, "item")).collect();
    assert_eq!(items.len(), 1, "one dropped item:\n{}", quiet(&ae));
    let (item, pos) = items[0];
    let lift = f64::from(0.1f32);
    for i in 0..3 {
        let (lo, hi) = (
            bounds.hit_lo[i] + if i == 1 { lift } else { 0.0 },
            bounds.hit_hi[i] + if i == 1 { lift } else { 0.0 },
        );
        assert!(
            pos[i] >= lo - 1e-6 && pos[i] <= hi + 1e-6,
            "dropped item at {pos:?}, expected {:?}..{:?} (+0.1 y)",
            bounds.hit_lo,
            bounds.hit_hi
        );
    }
    match last_meta(&ae, item, 8) {
        Some(MetaValue::Stack(s)) => assert_eq!(
            s.name(),
            "trident",
            "the dropped item is the trident: {}",
            s.show()
        ),
        other => panic!("dropped item data {other:?}"),
    }
    a.assert_healthy();
    d.assert_healthy();
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $call:expr)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            let b = Backend::smolmc(Spec::survival()).await;
            ($call)(&b).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            ($call)(&b).await;
        }
    )*};
}

cases! {
    (loyalty_one_returns_on_ported_tick, stock_loyalty_one_returns_on_ported_tick, |b| loyalty(b, 1)),
    (loyalty_two_returns_on_ported_tick, stock_loyalty_two_returns_on_ported_tick, |b| loyalty(b, 2)),
    (loyalty_three_returns_on_ported_tick, stock_loyalty_three_returns_on_ported_tick, |b| loyalty(b, 3)),
    (trident_without_loyalty_stays, stock_trident_without_loyalty_stays, |b| loyalty(b, 0)),
    (loyalty_one_returns_through_still_water, stock_loyalty_one_returns_through_still_water, |b| loyalty_in(b, 1, Env::Water)),
    (loyalty_three_returns_through_still_water, stock_loyalty_three_returns_through_still_water, |b| loyalty_in(b, 3, Env::Water)),
    (loyalty_one_follows_retreating_owner, stock_loyalty_one_follows_retreating_owner, |b| loyalty_in(b, 1, Env::Retreat)),
    (loyalty_three_follows_retreating_owner, stock_loyalty_three_follows_retreating_owner, |b| loyalty_in(b, 3, Env::Retreat)),
    (loyalty_trident_drops_for_spectator_owner, stock_loyalty_trident_drops_for_spectator_owner, spectator_owner),
}

/// Test-design self-check of the retreat and water scenarios: the ported
/// pickup tick is spread-independent, the retreat changes it, and every
/// spread sample's return crosses the water tunnel.
#[test]
fn edge_proj2_loyalty_designs() {
    for level in [1, 3] {
        let still = trident_bounds(FAR, level).pickup_tick.expect("returns");
        let moving = trident_bounds_path(FAR, level, &retreat_at)
            .pickup_tick
            .expect("returns to the retreating owner");
        assert!(
            moving > still,
            "Loyalty {level}: retreat pickup {moving} vs standing {still}"
        );
        for n in spread_grid(super::edge_proj_support::SPREAD, 9) {
            let mut trace = Vec::new();
            let r = trident_run_path(n, FAR, level, 120, &|_| A_POS, Some(&mut trace));
            assert!(
                trace[r.hit_tick as usize..].iter().any(|p| in_water(*p)),
                "Loyalty {level}: return misses the tunnel for {n:?}"
            );
        }
    }
}
