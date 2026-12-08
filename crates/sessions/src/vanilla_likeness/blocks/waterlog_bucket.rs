//! Awaiting independent validation. Bucket raycast and reversible waterlogging
//! across distinct SimpleWaterloggedBlock implementations.
use crate::vanilla_likeness::{
    harness::{
        Client, Spec,
        backend::Backend,
        packets::{Cb, out},
    },
    items::assert_inv,
    vanilla,
};
const P: [i32; 3] = [0, 64, 2];
const STAND: [f64; 3] = [0.5, 64., 0.5];
fn sound(a: &Client, m: usize, want: &str) -> Vec<(i32, f32, f32, bool)> {
    a.events_since(m)
        .into_iter()
        .filter_map(|e| match e.pkt {
            Cb::Sound {
                sound,
                inline,
                source,
                volume,
                pitch,
                ..
            } if inline
                .as_deref()
                .unwrap_or_else(|| vanilla::sound_name(sound))
                .trim_start_matches("minecraft:")
                == want =>
            {
                Some((source, volume, pitch, true))
            }
            Cb::SoundEntity {
                sound,
                inline,
                source,
                volume,
                pitch,
                ..
            } if inline
                .as_deref()
                .unwrap_or_else(|| vanilla::sound_name(sound))
                .trim_start_matches("minecraft:")
                == want =>
            {
                Some((source, volume, pitch, false))
            }
            _ => None,
        })
        .collect()
}
fn assert_state(a: &Client, o: &Client, block: &str, props: &[(&str, &str)], ctx: &str) {
    let expected = Some(vanilla::state(block, props));
    assert_eq!(
        a.st().block(P),
        expected,
        "{ctx}: actor exact {block} {props:?}"
    );
    assert_eq!(
        o.st().block(P),
        expected,
        "{ctx}: witness exact {block} {props:?}"
    );
}
/// VANILLA: BucketItem.use clips with Fluid.NONE when full, SOURCE_ONLY when
/// empty. For water and LiquidBlockContainer it targets clicked block.
/// SimpleWaterloggedBlock.placeLiquid toggles WATERLOGGED, schedules water
/// tick; pickupBlock toggles false and returns water bucket, if supported.
/// CampfireBlock/CandleBlock override placeLiquid to extinguish lit state;
/// inherited pickup does not relight. ItemUtils.createFilledResult transfers
/// exact bucket. Player.playSound excludes actor and uses PLAYERS; pouring
/// BucketItem.playEmptySound excludes actor and uses BLOCKS.
/// Fixture: support floor, player on same level, direct yaw=0 ray at center
/// of block's actual shape. No secondary use. Steps between pour and pickup
/// remain below water's five-tick scheduled spread window. Default or
/// explicit non-waterlogged properties are preserved exactly.
async fn scenario(
    b: &Backend,
    block: &str,
    base: &[(&str, &str)],
    height: f32,
    off: bool,
    extinguish: bool,
) {
    let a = b.join("WaterProbe").await;
    let o = b.join("WaterWitness").await;
    b.freeze().await;
    let pitch = ((1.62 - height) / 2.).atan().to_degrees();
    b.move_player(&a, "WaterProbe", STAND, Some((0., pitch)))
        .await;
    b.move_player(&o, "WaterWitness", [3.5, 64., 0.5], None)
        .await;
    b.set_block([0, 63, 2], "stone", &[]).await;
    for p in [[0, 65, 2], [0, 64, 1], [0, 64, 3], [-1, 64, 2], [1, 64, 2]] {
        b.set_block(p, "air", &[]).await;
    }
    let mut dry = base.to_vec();
    dry.push(("waterlogged", "false"));
    b.set_block(P, block, &dry).await;
    let slot = if off { 45 } else { 36 };
    let init = [(slot, "water_bucket", 1)];
    match b {
        Backend::SmolMc(s) => s.fixture_inventory(&a, &init).await,
        Backend::Stock(s) => {
            s.clear("WaterProbe").await;
            s.run(
                &format!(
                    "item replace entity WaterProbe {} with minecraft:water_bucket 1",
                    if off { "weapon.offhand" } else { "hotbar.0" }
                ),
                "Replaced ",
            )
            .await;
        }
    }
    a.send(out::set_carried_item(0));
    b.quiet().await;
    b.tick(1).await;
    b.refresh_inventory(&a).await;
    assert_inv(&a, &init, None, "PRECONDITION held full bucket");
    assert_state(&a, &o, block, &dry, "PRECONDITION dry block");
    let am = a.mark();
    let om = o.mark();
    a.send(out::use_item(if off { 1 } else { 0 }, 1, 0., pitch));
    b.quiet().await;
    b.tick(1).await;
    let mut wet = base.to_vec();
    if extinguish {
        let lit = wet
            .iter_mut()
            .find(|(k, _)| *k == "lit")
            .expect("source lit property");
        lit.1 = "false";
    }
    wet.push(("waterlogged", "true"));
    assert_state(&a, &o, block, &wet, "bucket waterlogs exact state");
    b.refresh_inventory(&a).await;
    assert_inv(
        &a,
        &[(slot, "bucket", 1)],
        None,
        "pour returns exact empty bucket",
    );
    assert_eq!(
        sound(&o, om, "item.bucket.empty"),
        vec![(4, 1., 1., true)],
        "witness pour sound"
    );
    assert!(
        sound(&a, am, "item.bucket.empty").is_empty(),
        "actor excluded from pour sound"
    );
    let am = a.mark();
    let om = o.mark();
    a.send(out::use_item(if off { 1 } else { 0 }, 2, 0., pitch));
    b.quiet().await;
    b.tick(1).await;
    let mut drained = wet;
    *drained.last_mut().unwrap() = ("waterlogged", "false");
    assert_state(
        &a,
        &o,
        block,
        &drained,
        "bucket drains exact state without relighting",
    );
    b.refresh_inventory(&a).await;
    assert_inv(&a, &init, None, "pickup returns exact filled bucket");
    assert_eq!(
        sound(&o, om, "item.bucket.fill"),
        vec![(7, 1., 1., true)],
        "witness pickup sound"
    );
    assert!(
        sound(&a, am, "item.bucket.fill").is_empty(),
        "actor excluded from pickup sound"
    );
    for p in [[0, 65, 2], [0, 64, 1], [0, 64, 3], [-1, 64, 2], [1, 64, 2]] {
        assert_eq!(
            a.st().block(p),
            Some(vanilla::default_state("air")),
            "no stray fluid {p:?}"
        );
    }
    a.assert_healthy();
    o.assert_healthy();
}
macro_rules! cases{($(($name:ident,$block:literal,$props:expr,$height:literal,$off:literal,$ext:literal)),* $(,)?)=>{$(#[tokio::test(start_paused=true)]async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$block,$props,$height,$off,$ext).await;})*};}
// Block class-specific source: SlabBlock (not DOUBLE), StairBlock,
// CrossCollisionBlock/FenceBlock/IronBarsBlock, WallBlock, ChainBlock,
// LanternBlock, TrapDoorBlock, AmethystClusterBlock, LightningRodBlock,
// CampfireBlock and CandleBlock. All non-fluid properties checked by state ID.
cases! {
(bottom_slab,"stone_slab",&[("type","bottom")],0.25,false,false),(top_slab,"stone_slab",&[("type","top")],0.75,true,false),
(bottom_stair,"oak_stairs",&[("facing","south"),("half","bottom"),("shape","straight")],0.25,false,false),
(top_stair,"oak_stairs",&[("facing","south"),("half","top"),("shape","straight")],0.75,true,false),
(fence,"oak_fence",&[],0.5,false,false),(iron_bars,"iron_bars",&[],0.5,true,false),(glass_pane,"glass_pane",&[],0.5,false,false),
(wall,"cobblestone_wall",&[],0.5,true,false),(chain,"iron_chain",&[("axis","y")],0.5,false,false),(lantern,"lantern",&[("hanging","false")],0.25,true,false),
(bottom_trapdoor,"iron_trapdoor",&[("half","bottom"),("open","false")],0.09,false,false),(top_trapdoor,"iron_trapdoor",&[("half","top"),("open","false")],0.91,true,false),
(rod,"lightning_rod",&[("facing","up"),("powered","false")],0.5,false,false),(amethyst,"amethyst_cluster",&[("facing","up")],0.25,true,false),
(candle_lit,"red_candle",&[("candles","1"),("lit","true")],0.2,false,true),(candle_unlit,"candle",&[("candles","1"),("lit","false")],0.2,true,false),
(campfire_lit,"campfire",&[("lit","true"),("signal_fire","false")],0.2,false,true),(soul_campfire_lit,"soul_campfire",&[("lit","true"),("signal_fire","false")],0.2,true,true)}
macro_rules! stock{($(($name:ident,$block:literal,$props:expr,$height:literal,$off:literal,$ext:literal)),* $(,)?)=>{$(#[tokio::test]#[ignore="needs live stock 26.3"]async fn $name(){let b=Backend::stock("smolmc-flat").await;scenario(&b,$block,$props,$height,$off,$ext).await;})*};}
stock! {(stock_bottom_slab,"stone_slab",&[("type","bottom")],0.25,false,false),(stock_top_trapdoor,"iron_trapdoor",&[("half","top"),("open","false")],0.91,true,false),(stock_campfire,"campfire",&[("lit","true"),("signal_fire","false")],0.2,false,true)}
