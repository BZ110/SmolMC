//! Vanilla neighbor-cascade, falling-drop, farmland, cactus, and fire parity tests
//! derived from `unz/`.
//!
//! Covers:
//! - Support-break cascades: `torch`, `wall_torch`, `ladder`, `rail`, `redstone_wire`,
//!   `white_carpet`, `wheat`, `sugar_cane`, `oak_door`, `white_bed`
//! - `CactusBlock` adjacent solid block break (`CactusBlock.java`)
//! - `FarmlandBlock` trampling (`fallDistance > 0.5`) & hydration within +/-4 X/Z (`FarmlandBlock.java`)
//! - `FallingBlockEntity` dropping `sand` / `gravel` as item when landing on `torch` (`FallingBlockEntity.java`)
//! - `FlintAndSteelItem` & `FireBlock`: ignition, `netherrack` infiniburn persistence,
//!   wood burn/spread, and water extinguishment (`FlintAndSteelItem.java`, `FireBlock.java`, `infiniburn_overworld.json`)

use super::util::*;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::{Client, Server, Spec};
use crate::vanilla_likeness::vanilla;
use std::collections::BTreeMap;

async fn setup_controlled(tool: &str) -> (Server, Client, i32) {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Miner").await;
    if tool != "hand" {
        s.fixture_inventory(&a, &[(36, tool, 64)]).await;
    }
    let pos = a.position();
    let y = pos[1].floor() as i32;
    let stand = [pos[0].floor() + 0.5, f64::from(y), pos[2].floor() + 0.5];
    a.move_to(stand, true);
    s.tick(1).await;
    (s, a, y)
}

async fn mine_full(s: &Server, a: &Client, pos: [i32; 3], ticks: u64, seq: i32) {
    start(a, pos, seq);
    s.settle().await;
    if ticks > 0 {
        s.tick(ticks).await;
        stop(a, pos, seq + 1);
        s.settle().await;
    }
    s.tick(2).await;
}

async fn fall_onto(s: &Server, a: &Client, peak_y: f64, land: [f64; 3], step_size: f64) {
    let mut p = a.position();
    a.st().position = Some(p);
    a.send_all(vec![out::move_pos(p, false), out::client_tick_end()]);
    s.tick(1).await;

    let mut cur_y = p[1];
    while cur_y < peak_y {
        cur_y = (cur_y + 4.0).min(peak_y);
        p = [p[0], cur_y, p[2]];
        a.st().position = Some(p);
        a.send_all(vec![out::move_pos(p, false), out::client_tick_end()]);
        s.tick(1).await;
    }
    if (land[0], land[2]) != (p[0], p[2]) {
        p = [land[0], cur_y, land[2]];
        a.st().position = Some(p);
        a.send_all(vec![out::move_pos(p, false), out::client_tick_end()]);
        s.tick(1).await;
    }
    loop {
        let ny = (cur_y - step_size).max(land[1]);
        let next = [land[0], ny, land[2]];
        let on_ground = ny <= land[1];
        a.st().position = Some(next);
        a.send_all(vec![out::move_pos(next, on_ground), out::client_tick_end()]);
        s.tick(1).await;
        if on_ground {
            break;
        }
        cur_y = ny;
    }
}

fn dropped_counts(ev: &[crate::vanilla_likeness::harness::Event]) -> BTreeMap<String, i32> {
    let mut counts = BTreeMap::new();
    for (_, _, _, stack) in item_drops(ev) {
        if let Some((name, n)) = stack {
            *counts.entry(name).or_default() += n;
        }
    }
    counts
}

// ============================================================================
// 1. Support-break cascades (4 tests covering all 10 dependent blocks)
// ============================================================================

/// VANILLA: `BaseTorchBlock.updateShape` (checks `DOWN` support) and `WallTorchBlock.updateShape`
/// (checks `facing.getOpposite()` support): breaking the supporting `stone` block breaks
/// the attached `torch` / `wall_torch` and drops `torch`.
/// EXPECT: mining `stone` below `torch` (`[2, y+1, 0]`) and behind `wall_torch[facing=east]`
///   (`[2, y+2, 2]`) sets both torches to `air` and drops `torch` + `stone`.
/// DETECTS: floating torches or missing item drops when support is mined.
#[tokio::test(start_paused = true)]
async fn support_break_torch_and_wall_torch_drop_torch_item() {
    let (s, a, y) = setup_controlled("diamond_pickaxe").await;

    // Floor torch on [2, y, 0] stone.
    let support1 = [2, y, 0];
    let torch = [2, y + 1, 0];
    s.fixture_block(support1, "stone", &[]).await;
    s.fixture_block(torch, "torch", &[]).await;

    // Wall torch on [1, y+1, 2] stone's east face -> [2, y+1, 2].
    let support2 = [1, y + 1, 2];
    let wall_torch = [2, y + 1, 2];
    s.fixture_block(support2, "stone", &[]).await;
    s.fixture_block(wall_torch, "wall_torch", &[("facing", "east")])
        .await;
    s.tick(1).await;

    let mark1 = a.mark();
    mine_full(&s, &a, support1, 5, 1).await;
    assert_eq!(block_at(&a, support1), vanilla::default_state("air"));
    assert_eq!(block_at(&a, torch), vanilla::default_state("air"));
    let d1 = dropped_counts(&a.events_since(mark1));
    assert_eq!(
        d1.get("torch").copied().unwrap_or(0),
        1,
        "floor torch drop: {d1:?}"
    );

    let mark2 = a.mark();
    mine_full(&s, &a, support2, 5, 10).await;
    assert_eq!(block_at(&a, support2), vanilla::default_state("air"));
    assert_eq!(block_at(&a, wall_torch), vanilla::default_state("air"));
    let d2 = dropped_counts(&a.events_since(mark2));
    assert_eq!(
        d2.get("torch").copied().unwrap_or(0),
        1,
        "wall torch drop: {d2:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `LadderBlock.updateShape`, `BaseRailBlock.neighborChanged`,
/// `RedstoneWireBlock.updateShape`, `CarpetBlock.updateShape`:
/// breaking the attached support block removes each dependent block and drops its item.
/// EXPECT: `ladder`, `rail`, `redstone_wire`, and `white_carpet` all become `air` and drop
///   `ladder`, `rail`, `redstone`, and `white_carpet` respectively when support is mined.
/// DETECTS: floating ladders/rails/wire/carpets or missing cascade drops.
#[tokio::test(start_paused = true)]
async fn support_break_ladder_rail_redstone_wire_and_carpet_drop_items() {
    let (s, a, y) = setup_controlled("diamond_pickaxe").await;

    let cases: &[([i32; 3], [i32; 3], &str, &[(&str, &str)], &str)] = &[
        (
            [1, y + 1, -2],
            [2, y + 1, -2],
            "ladder",
            &[("facing", "east")],
            "ladder",
        ),
        ([2, y, 0], [2, y + 1, 0], "rail", &[], "rail"),
        ([2, y, 2], [2, y + 1, 2], "redstone_wire", &[], "redstone"),
        (
            [2, y, 4],
            [2, y + 1, 4],
            "white_carpet",
            &[],
            "white_carpet",
        ),
    ];

    for (idx, &(sup, dep, block, props, want_drop)) in cases.iter().enumerate() {
        // Keep player close enough to reach z=4 cleanly.
        if sup[2] == 4 {
            a.move_to([0.5, f64::from(y), 3.5], true);
            s.tick(1).await;
        }
        s.fixture_block(sup, "stone", &[]).await;
        s.fixture_block(dep, block, props).await;
        s.tick(1).await;
        let mark = a.mark();
        mine_full(&s, &a, sup, 5, (idx as i32) * 10 + 1).await;
        assert_eq!(
            block_at(&a, sup),
            vanilla::default_state("air"),
            "{block} support"
        );
        assert_eq!(
            block_at(&a, dep),
            vanilla::default_state("air"),
            "{block} must break when support {sup:?} is mined"
        );
        let drops = dropped_counts(&a.events_since(mark));
        assert_eq!(
            drops.get(want_drop).copied().unwrap_or(0),
            1,
            "{block} cascade expected 1 `{want_drop}` drop, got {drops:?}"
        );
    }
    a.assert_healthy();
}

/// VANILLA: `VegetationBlock.updateShape` (`CropBlock.mayPlaceOn` requires `farmland`)
/// and `SugarCaneBlock.updateShape` (schedules 1-tick check when support breaks).
/// EXPECT: mining `farmland` under `wheat` sets `wheat` to `air`; breaking bottom `sugar_cane`
///   cascades to the upper `sugar_cane` within 2 ticks and drops 2 `sugar_cane`.
/// DETECTS: floating wheat/sugar_cane or missing multi-block sugar_cane cascade.
#[tokio::test(start_paused = true)]
async fn support_break_wheat_and_stacked_sugar_cane_cascade() {
    let (s, a, y) = setup_controlled("diamond_shovel").await;

    // Wheat on farmland at [2, y, 0].
    let farm = [2, y, 0];
    let wheat = [2, y + 1, 0];
    s.fixture_block(farm, "farmland", &[("moisture", "0")])
        .await;
    s.fixture_block(wheat, "wheat", &[("age", "0")]).await;
    s.tick(1).await;
    mine_full(&s, &a, farm, 2, 1).await;
    assert_eq!(block_at(&a, farm), vanilla::default_state("air"));
    assert_eq!(block_at(&a, wheat), vanilla::default_state("air"));

    // 2-tall sugar_cane on sand next to water.
    let sand = [2, y - 1, 2];
    let water = [3, y - 1, 2];
    let cane_bot = [2, y, 2];
    let cane_top = [2, y + 1, 2];
    s.fixture_block(sand, "sand", &[]).await;
    s.fixture_block(water, "water", &[("level", "0")]).await;
    s.fixture_block(cane_bot, "sugar_cane", &[("age", "0")])
        .await;
    s.fixture_block(cane_top, "sugar_cane", &[("age", "0")])
        .await;
    s.tick(1).await;

    let mark = a.mark();
    // sugar_cane is instabreak on START.
    start(&a, cane_bot, 10);
    s.settle().await;
    s.tick(3).await;
    assert_eq!(block_at(&a, cane_bot), vanilla::default_state("air"));
    assert_eq!(block_at(&a, cane_top), vanilla::default_state("air"));
    let drops = dropped_counts(&a.events_since(mark));
    assert_eq!(
        drops.get("sugar_cane").copied().unwrap_or(0),
        2,
        "2-tall sugar_cane cascade drops: {drops:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `DoorBlock.updateShape`: breaking the support below `half=lower` removes
/// `lower`, which cascades to remove `half=upper`; `AbstractBedBlock.updateShape`:
/// breaking `part=foot` removes `part=head` (and drops 1 `white_bed`).
/// EXPECT: both halves of `oak_door` and both halves of `white_bed` become `air`.
/// DETECTS: orphaned door upper half or orphaned bed head half.
#[tokio::test(start_paused = true)]
async fn support_break_oak_door_and_white_bed_remove_both_halves() {
    let (s, a, y) = setup_controlled("oak_door").await;

    // Place oak_door on stone at [2, y, 0] -> door at y+1 (lower) and y+2 (upper).
    let door_sup = [2, y, 0];
    let door_lo = [2, y + 1, 0];
    let door_up = [2, y + 2, 0];
    s.fixture_block(door_sup, "stone", &[]).await;
    s.tick(1).await;
    use_on(&a, door_sup, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert!(describe(block_at(&a, door_lo)).starts_with("oak_door["));
    assert!(describe(block_at(&a, door_up)).starts_with("oak_door["));

    s.fixture_inventory(&a, &[(36, "diamond_pickaxe", 1)]).await;
    mine_full(&s, &a, door_sup, 5, 2).await;
    assert_eq!(block_at(&a, door_lo), vanilla::default_state("air"));
    assert_eq!(block_at(&a, door_up), vanilla::default_state("air"));

    // Place white_bed foot=[2, y, 2], head=[3, y, 2] facing east.
    let foot = [2, y, 2];
    let head = [3, y, 2];
    s.fixture_block(
        foot,
        "white_bed",
        &[("facing", "east"), ("part", "foot"), ("occupied", "false")],
    )
    .await;
    s.fixture_block(
        head,
        "white_bed",
        &[("facing", "east"), ("part", "head"), ("occupied", "false")],
    )
    .await;
    s.tick(1).await;

    s.fixture_inventory(&a, &[]).await;
    let mark = a.mark();
    mine_full(&s, &a, foot, 5, 10).await;
    assert_eq!(block_at(&a, foot), vanilla::default_state("air"));
    assert_eq!(block_at(&a, head), vanilla::default_state("air"));
    let drops = dropped_counts(&a.events_since(mark));
    assert_eq!(
        drops.get("white_bed").copied().unwrap_or(0),
        1,
        "white_bed drop count: {drops:?}"
    );
    a.assert_healthy();
}

// ============================================================================
// 2. Cactus adjacent solid block break (1 test)
// ============================================================================

/// VANILLA: `CactusBlock.updateShape` + `canSurvive`: if any horizontal neighbor
/// `isSolid()`, `ticks.scheduleTick(pos, this, 1)` destroys the cactus on the next tick.
/// EXPECT: placing `stone` adjacent to `cactus` at `[2, y, 0]` causes `cactus` to break
///   into `air` and drop 1 `cactus` item.
/// DETECTS: cactus surviving next to a solid block or failing to drop item.
#[tokio::test(start_paused = true)]
async fn cactus_breaks_when_adjacent_solid_block_is_placed() {
    let (s, a, y) = setup_controlled("stone").await;
    let cactus = [2, y, 0];
    s.fixture_block([2, y - 1, 0], "sand", &[]).await;
    s.fixture_block(cactus, "cactus", &[("age", "0")]).await;
    s.tick(1).await;

    let mark = a.mark();
    use_on(&a, [3, y - 1, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(2).await;

    assert_eq!(block_at(&a, [3, y, 0]), vanilla::default_state("stone"));
    assert_eq!(block_at(&a, cactus), vanilla::default_state("air"));
    let drops = dropped_counts(&a.events_since(mark));
    assert_eq!(
        drops.get("cactus").copied().unwrap_or(0),
        1,
        "cactus break drop:\n{}",
        show(&a.events_since(mark))
    );
    a.assert_healthy();
}

// ============================================================================
// 3. Farmland trampling & hydration (3 tests)
// ============================================================================

/// VANILLA: `FarmlandBlock.fallOn`:
/// `if (random.nextFloat() < fallDistance - 0.5D && entity instanceof LivingEntity)`
/// calls `turnToBaseBlock`, converting `farmland` to `dirt`.
/// EXPECT: falling 2+ blocks onto `farmland` (`fallDistance - 0.5 >= 1.5 > 1.0`)
///   deterministically converts `farmland` to `dirt`.
/// DETECTS: missing farmland trampling or ignored fallDistance on landing.
#[tokio::test(start_paused = true)]
async fn farmland_trampled_to_dirt_when_falling_over_half_block() {
    let (s, a, y) = setup_controlled("hand").await;
    let farm = [2, y - 1, 0];
    s.fixture_block(farm, "farmland", &[("moisture", "0")])
        .await;
    s.tick(1).await;

    // Farmland top is y - 1 + 15/16 = y - 0.0625. Fall from y + 2.5 -> fallDistance >= 2.5.
    fall_onto(
        &s,
        &a,
        f64::from(y) + 2.5,
        [2.5, f64::from(y) - 0.0625, 0.5],
        0.5,
    )
    .await;
    s.tick(1).await;

    assert_eq!(
        block_at(&a, farm),
        vanilla::default_state("dirt"),
        "expected farmland at {farm:?} to trample to dirt, got {}",
        describe(block_at(&a, farm))
    );
    a.assert_healthy();
}

/// VANILLA: `FarmlandBlock.fallOn`: `random.nextFloat() < fallDistance - 0.5D` is
/// impossible when `fallDistance <= 0.5D`.
/// EXPECT: falling `0.4` blocks onto `farmland` keeps it `farmland[moisture=0]`.
/// DETECTS: trampling farmland on any touch/small step regardless of `fallDistance > 0.5`.
#[tokio::test(start_paused = true)]
async fn farmland_not_trampled_on_short_fall_below_half_block() {
    let (s, a, y) = setup_controlled("hand").await;
    let farm = [2, y - 1, 0];
    s.fixture_block(farm, "farmland", &[("moisture", "0")])
        .await;
    s.tick(1).await;

    fall_onto(
        &s,
        &a,
        f64::from(y) + 0.3,
        [2.5, f64::from(y) - 0.0625, 0.5],
        0.4,
    )
    .await;
    s.tick(1).await;

    assert_eq!(
        block_at(&a, farm),
        vanilla::state("farmland", &[("moisture", "0")]),
        "short fall must not trample farmland"
    );
    a.assert_healthy();
}

/// VANILLA: `FarmlandBlock.isNearWater` scans `pos.offset(-4, 0, -4)` to `pos.offset(4, 1, 4)`
/// for `FluidTags.WATER`; `randomTick` sets `moisture = 7` when near water.
/// EXPECT: farmland within +/-4 blocks X/Z at the same Y hydrates to `moisture=7`,
///   whereas control farmland at `dx = 6` never hydrates to `moisture=7`.
/// DETECTS: wrong 4-block hydration radius or missing `moisture=7` random-tick hydration.
#[tokio::test(start_paused = true)]
async fn farmland_within_4_blocks_of_water_hydrates_to_moisture_7() {
    let (s, a, y) = setup_controlled("hand").await;
    let water = [2, y - 1, 0];
    s.fixture_block(water, "water", &[("level", "0")]).await;

    // 7x7 ring of farmland[moisture=0] at dx, dz in -3..=3 around water (all within +/-4).
    let mut ring = Vec::new();
    for dx in -3..=3 {
        for dz in -3..=3 {
            if dx == 0 && dz == 0 {
                continue;
            }
            let p = [water[0] + dx, y - 1, water[2] + dz];
            s.fixture_block(p, "farmland", &[("moisture", "0")]).await;
            ring.push(p);
        }
    }
    // Control farmland at dx = 6 (outside +/-4).
    let dry_ctrl = [water[0] + 6, y - 1, water[2]];
    s.fixture_block(dry_ctrl, "farmland", &[("moisture", "0")])
        .await;
    s.tick(1).await;

    let wet = vanilla::state("farmland", &[("moisture", "7")]);
    s.until(&a, 250, "farmland hydration within +/-4 of water", |st| {
        ring.iter().any(|&p| st.block(p) == Some(wet))
    })
    .await;

    assert_ne!(
        block_at(&a, dry_ctrl),
        wet,
        "farmland outside +/-4 blocks of water must not hydrate to moisture=7"
    );
    a.assert_healthy();
}

// ============================================================================
// 4. Falling sand/gravel on torch drops item (1 test)
// ============================================================================

/// VANILLA: `FallingBlockEntity.tick`: when a falling block lands on a non-replaceable
/// block such as `torch` (`!mayReplace`), it discards and calls `spawnAtLocation(block)`.
/// EXPECT: unsupported `sand` and `gravel` falling onto `torch` leave `torch` intact
///   and drop `sand` and `gravel` items respectively.
/// DETECTS: falling blocks overwriting torches or vanishing without dropping items.
#[tokio::test(start_paused = true)]
async fn falling_sand_and_gravel_drop_as_items_when_landing_on_torch() {
    let (s, a, y) = setup_controlled("sand").await;

    // Sand at [2, y+2, 0] above torch at [2, y, 0].
    let torch1 = [2, y, 0];
    let sand_sup = [1, y + 2, 0];
    let sand_pos = [2, y + 2, 0];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block(torch1, "torch", &[]).await;
    s.fixture_block(sand_sup, "stone", &[]).await;

    // Gravel at [2, y+2, 2] above torch at [2, y, 2].
    let torch2 = [2, y, 2];
    let gravel_sup = [1, y + 2, 2];
    let gravel_pos = [2, y + 2, 2];
    s.fixture_block([2, y - 1, 2], "stone", &[]).await;
    s.fixture_block(torch2, "torch", &[]).await;
    s.fixture_block(gravel_sup, "stone", &[]).await;
    s.tick(1).await;

    let mark = a.mark();
    use_on(&a, sand_sup, EAST, face_center(EAST), 1);
    s.settle().await;
    s.tick(1).await;
    s.fixture_inventory(&a, &[(36, "gravel", 1)]).await;
    use_on(&a, gravel_sup, EAST, face_center(EAST), 2);
    s.settle().await;
    s.tick(20).await;

    assert_eq!(block_at(&a, sand_pos), vanilla::default_state("air"));
    assert_eq!(block_at(&a, gravel_pos), vanilla::default_state("air"));
    assert_eq!(block_at(&a, torch1), vanilla::default_state("torch"));
    assert_eq!(block_at(&a, torch2), vanilla::default_state("torch"));
    let drops = dropped_counts(&a.events_since(mark));
    assert_eq!(
        drops.get("sand").copied().unwrap_or(0),
        1,
        "sand drop: {drops:?}"
    );
    assert_eq!(
        drops.get("gravel").copied().unwrap_or(0),
        1,
        "gravel drop: {drops:?}"
    );
    a.assert_healthy();
}

// ============================================================================
// 5. Flint & steel + fire persistence, wood burn/spread, water extinguish (3 tests)
// ============================================================================

/// VANILLA: `FlintAndSteelItem.useOn`: clicking a sturdy top surface places
/// `BaseFireBlock.getState`, plays `item.flintandsteel.use` (`SoundSource.BLOCKS`),
/// and deals 1 durability wear (`hurtAndBreak(1)`).
/// The sound is `level.playSound(player, ...)` (`FlintAndSteelItem.java:58`),
/// so the igniting player is excluded.
/// EXPECT: clicking `stone` at `[2, y-1, 0]` places `fire` at `[2, y, 0]`, an
///   observer hears `minecraft:item.flintandsteel.use`, the igniting player
///   receives no such sound, and `flint_and_steel` damage becomes `1`.
/// DETECTS: flint_and_steel failing to ignite fire, missing sound, wrong sound
///   recipients, or missing durability wear.
/// CORRECTION 2026-12-06: previously required the sound on the igniting player.
#[tokio::test(start_paused = true)]
async fn flint_and_steel_ignites_fire_on_ground_with_sound_and_wear() {
    let (s, a, y) = setup_controlled("flint_and_steel").await;
    let ground = [2, y - 1, 0];
    let fire_pos = [2, y, 0];
    s.fixture_block(ground, "stone", &[]).await;
    s.tick(1).await;
    let o = join_observer(&s, "Listener", [0.5, f64::from(y), 3.5]).await;

    let mark = a.mark();
    let omark = o.mark();
    use_on(&a, ground, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;

    let desc = describe(block_at(&a, fire_pos));
    assert!(
        desc.starts_with("fire["),
        "expected fire at {fire_pos:?}, got {desc}"
    );
    let tool = held(&a);
    assert_eq!((tool.name(), tool.damage()), ("flint_and_steel", Some(1)));
    let oev = o.events_since(omark);
    assert!(
        sounds(&oev)
            .iter()
            .any(|(_, n, src, _, _, _)| *src == SOURCE_BLOCKS
                && n == "minecraft:item.flintandsteel.use"),
        "observer expected item.flintandsteel.use:\n{}",
        show(&oev)
    );
    let ev = a.events_since(mark);
    assert!(
        sounds_named(&ev, "minecraft:item.flintandsteel.use").is_empty(),
        "the igniting player is excluded from its own flint sound:\n{}",
        show(&ev)
    );
    o.assert_healthy();
    a.assert_healthy();
}

/// VANILLA: `FireBlock.tick` + `data/minecraft/tags/block/infiniburn_overworld.json`:
/// fire on `netherrack` (`infiniBurn = true`) never ages out (`age > 3` removal skipped),
/// whereas fire on non-flammable `stone` extinguishes once `age > 3`.
/// EXPECT: fire on a 4x4 `stone` patch begins extinguishing to `air`, while fire on
///   `netherrack` at `[2, y, 0]` remains `fire` past that burnout.
/// DETECTS: netherrack fire burning out or stone fire living forever.
#[tokio::test(start_paused = true)]
async fn fire_on_netherrack_persists_past_stone_fire_burnout() {
    let (s, a, y) = setup_controlled("hand").await;
    let nether_fire = [2, y, 0];
    s.fixture_block([2, y - 1, 0], "netherrack", &[]).await;
    s.fixture_block(nether_fire, "fire", &[("age", "0")]).await;

    let mut stone_fires = Vec::new();
    for dx in 0..4 {
        for dz in 4..8 {
            let g = [2 + dx, y - 1, dz];
            let f = [2 + dx, y, dz];
            s.fixture_block(g, "stone", &[]).await;
            s.fixture_block(f, "fire", &[("age", "0")]).await;
            stone_fires.push(f);
        }
    }
    s.tick(1).await;

    let air = vanilla::default_state("air");
    s.until(&a, 800, "at least one stone fire cell burns out", |st| {
        stone_fires.iter().any(|&p| st.block(p) == Some(air))
    })
    .await;

    assert!(
        describe(block_at(&a, nether_fire)).starts_with("fire["),
        "fire on netherrack must persist past stone burnout, got {}",
        describe(block_at(&a, nether_fire))
    );
    a.assert_healthy();
}

/// VANILLA: `FireBlock.tick` (`checkBurnOut` + spread onto `oak_planks` with `ignite=5, burn=20`)
/// and `FlowingFluid`: water flowing into fire extinguishes it (`air`).
/// EXPECT: fire adjacent to `oak_planks` either consumes an `oak_planks` block or spreads fire
///   to an adjacent air cell; pouring water next to fire extinguishes it within 6 ticks.
/// DETECTS: non-burning/non-spreading wood fire or fire surviving water contact.
#[tokio::test(start_paused = true)]
async fn fire_burns_or_spreads_on_wood_and_extinguishes_in_water() {
    let (s, a, y) = setup_controlled("water_bucket").await;

    // Part A: water at [2, y, -3] spreads in 5 ticks into fire at [2, y, -2] on netherrack.
    let wet_fire = [2, y, -2];
    s.fixture_block([2, y - 1, -2], "netherrack", &[]).await;
    s.fixture_block([2, y - 1, -3], "stone", &[]).await;
    s.fixture_block(wet_fire, "fire", &[("age", "0")]).await;
    s.tick(1).await;
    use_on(&a, [2, y - 1, -3], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(6).await;
    assert!(
        !describe(block_at(&a, wet_fire)).starts_with("fire["),
        "water flow must extinguish fire at {wet_fire:?}, got {}",
        describe(block_at(&a, wet_fire))
    );

    // Part B: 4 fire cells adjacent to oak_planks blocks + open air above for spread.
    let mut planks = Vec::new();
    let mut spread_air = Vec::new();
    for idx in 0..4 {
        let bx = 2 + idx * 3;
        let plank = [bx, y, 2];
        let fire_pos = [bx - 1, y, 2];
        let air_above = [bx, y + 1, 2];
        s.fixture_block([bx - 1, y - 1, 2], "netherrack", &[]).await;
        s.fixture_block(plank, "oak_planks", &[]).await;
        s.fixture_block(fire_pos, "fire", &[("age", "0")]).await;
        planks.push(plank);
        spread_air.push(air_above);
    }
    s.tick(1).await;

    let plank_id = vanilla::default_state("oak_planks");
    s.until(&a, 450, "fire burns oak_planks or spreads", |st| {
        planks.iter().any(|&p| st.block(p) != Some(plank_id))
            || spread_air.iter().any(|&p| {
                st.block(p)
                    .is_some_and(|id| vanilla::describe_state(id).starts_with("fire["))
            })
    })
    .await;
    a.assert_healthy();
}
