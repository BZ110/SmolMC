//! Candidate exhaustive ordinary bucket/bottle dispatch matrix. Awaiting review.
use super::util::{P, SOURCE_BLOCKS, STAND, WEST, face_center, sound_pos, sounds, use_on};
use crate::vanilla_likeness::{
    harness::{Client, Spec, backend::Backend, packets::Component},
    items::assert_inv,
    vanilla,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fill {
    Empty,
    Water(u8),
    Lava,
    Snow(u8),
}
impl Fill {
    fn parts(self) -> (&'static str, Option<u8>) {
        match self {
            Self::Empty => ("cauldron", None),
            Self::Water(n) => ("water_cauldron", Some(n)),
            Self::Lava => ("lava_cauldron", None),
            Self::Snow(n) => ("powder_snow_cauldron", Some(n)),
        }
    }
    fn state(self) -> i32 {
        let (name, n) = self.parts();
        if let Some(n) = n {
            vanilla::state(name, &[("level", &n.to_string())])
        } else {
            vanilla::default_state(name)
        }
    }
    async fn place(self, b: &Backend) {
        let (name, n) = self.parts();
        if let Some(n) = n {
            b.set_block(P, name, &[("level", &n.to_string())]).await;
        } else {
            b.set_block(P, name, &[]).await;
        }
        b.tick(1).await;
    }
}
/// CauldronInteractions.bootStrap/addDefaultInteractions/fillBucket/emptyBucket;
/// fillLavaInteraction/fillPowderSnowInteraction reject water immediately above;
/// WATER.GLASS_BOTTLE lowers by one (level1 becomes empty). All other glass
/// bottle dispatches pass. ItemUtils.createFilledResult preserves input in
/// creative, avoids duplicate result, otherwise replaces last input or inserts
/// result in inventory. SoundSource.BLOCKS at block center, volume/pitch 1.
/// LIMITS: only direct USE_ITEM_ON (no client fallback air-use), plain input
/// components, empty remaining inventory, no rain, and known top fluid state.
fn expected(fill: Fill, item: &str, under: bool) -> Option<(Fill, &'static str, &'static str)> {
    match (item, fill, under) {
        ("water_bucket", _, _) => Some((Fill::Water(3), "bucket", "item.bucket.empty")),
        ("lava_bucket", _, false) => Some((Fill::Lava, "bucket", "item.bucket.empty_lava")),
        ("powder_snow_bucket", _, false) => {
            Some((Fill::Snow(3), "bucket", "item.bucket.empty_powder_snow"))
        }
        ("bucket", Fill::Water(3), _) => Some((Fill::Empty, "water_bucket", "item.bucket.fill")),
        ("bucket", Fill::Snow(3), _) => Some((
            Fill::Empty,
            "powder_snow_bucket",
            "item.bucket.fill_powder_snow",
        )),
        ("bucket", Fill::Lava, _) => Some((Fill::Empty, "lava_bucket", "item.bucket.fill_lava")),
        ("glass_bottle", Fill::Water(n), _) => Some((
            if n == 1 {
                Fill::Empty
            } else {
                Fill::Water(n - 1)
            },
            "potion",
            "item.bottle.fill",
        )),
        _ => None,
    }
}
fn sound_events(a: &Client, mark: usize) -> Vec<(String, i32, [i32; 3], f32, f32)> {
    sounds(&a.events_since(mark))
        .into_iter()
        .filter_map(|(_, name, source, pos, volume, pitch)| {
            let bare = name.strip_prefix("minecraft:").unwrap_or(&name);
            (pos == sound_pos(P)
                && (bare.starts_with("item.bucket.") || bare.starts_with("item.bottle.")))
            .then(|| (bare.to_owned(), source, pos, volume, pitch))
        })
        .collect()
}
async fn attempt(
    b: &Backend,
    a: &Client,
    fill: Fill,
    item: &'static str,
    count: i32,
    creative: bool,
    under: bool,
    seq: i32,
) {
    let above = [P[0], P[1] + 1, P[2]];
    assert_eq!(
        a.st().block(P),
        Some(fill.state()),
        "PRECONDITION exact cauldron state {fill:?}"
    );
    assert_eq!(
        a.st().block(above),
        Some(vanilla::default_state(if under { "water" } else { "air" })),
        "PRECONDITION overhead fluid gate"
    );
    assert_inv(
        a,
        &[(36, item, count)],
        None,
        "PRECONDITION exact input inventory",
    );
    let mark = a.mark();
    use_on(a, P, WEST, face_center(WEST), seq);
    b.quiet().await;
    b.tick(2).await;
    b.refresh_inventory(a).await;
    if let Some((dst, result, sound)) = expected(fill, item, under) {
        assert_eq!(
            a.st().block(P),
            Some(dst.state()),
            "cauldron exact transition {fill:?} with {item}"
        );
        if creative {
            assert_inv(
                a,
                &[(36, item, count), (37, result, 1)],
                None,
                "creative preserves input and adds result",
            );
        } else if count == 1 {
            assert_inv(a, &[(36, result, 1)], None, "last input replaced by result");
        } else {
            assert_inv(
                a,
                &[(36, item, count - 1), (37, result, 1)],
                None,
                "one input consumed and result inserted",
            );
        }
        if result == "potion" {
            let slot = if creative || count > 1 { 37 } else { 36 };
            let s = a.st().inventory[slot].clone();
            let water = vanilla::POTIONS.iter().position(|n| *n == "water").unwrap() as i32;
            assert!(s.components.iter().any(|(k,v)|*k==vanilla::component_id("potion_contents")&&matches!(v,Component::Potion{potion:Some(p),color:None,effects:0,name:None} if *p==water)),"water bottle has exact water potion component: {s:?}");
        }
        assert_eq!(
            sound_events(a, mark),
            vec![(sound.into(), SOURCE_BLOCKS, sound_pos(P), 1.0, 1.0)],
            "exact bucket/bottle sound once"
        );
    } else {
        assert_eq!(
            a.st().block(P),
            Some(fill.state()),
            "rejected dispatch preserves cauldron"
        );
        assert_inv(
            a,
            &[(36, item, count)],
            None,
            "rejected dispatch preserves input",
        );
        assert!(
            sound_events(a, mark).is_empty(),
            "rejected dispatch has no bucket/bottle sound"
        );
    }
    a.assert_healthy();
}
async fn scenario(
    b: &Backend,
    fill: Fill,
    item: &'static str,
    count: i32,
    creative: bool,
    under: bool,
) {
    let a = b.join("CauldronProbe").await;
    b.freeze().await;
    b.move_player(&a, "CauldronProbe", STAND, None).await;
    if creative {
        match b {
            Backend::SmolMc(s) => s.fixture_game_mode(&a, 1).await,
            Backend::Stock(s) => s.gamemode("creative", "CauldronProbe").await,
        };
        b.tick(1).await;
    }
    assert_eq!(
        a.st().game_mode,
        Some(if creative { 1 } else { 0 }),
        "PRECONDITION exact mode"
    );
    b.set_hotbar0(&a, "CauldronProbe", Some((item, count)))
        .await;
    b.refresh_inventory(&a).await;
    let above = [P[0], P[1] + 1, P[2]];
    // Confine water above so the interaction face remains accessible.
    if under {
        for p in [[1, 65, 0], [3, 65, 0], [2, 65, -1], [2, 65, 1], [2, 66, 0]] {
            b.set_block(p, "stone", &[]).await;
        }
    }
    b.set_block(above, if under { "water" } else { "air" }, &[])
        .await;
    b.set_block([2, 63, 0], "stone", &[]).await;
    fill.place(b).await;
    attempt(b, &a, fill, item, count, creative, under, 1).await;
    if expected(fill, item, under).is_none() {
        // Same input + action, only dispatch gate changes. Prevent a false
        // rejection pass if cauldron interactions are unimplemented entirely.
        b.set_block(above, "air", &[]).await;
        let positive = if item == "bucket" || item == "glass_bottle" {
            Fill::Water(3)
        } else {
            fill
        };
        positive.place(b).await;
        attempt(b, &a, positive, item, count, creative, false, 2).await;
    }
}
macro_rules! cases{($(($name:ident,$fill:expr,$item:literal,$count:literal,$creative:literal,$under:literal)),* $(,)?)=>{$(
#[tokio::test(start_paused=true)] async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$fill,$item,$count,$creative,$under).await;}
)*};}
cases!(
    (
        empty_bucket_1_survival,
        Fill::Empty,
        "bucket",
        1,
        false,
        false
    ),
    (
        empty_bucket_2_survival,
        Fill::Empty,
        "bucket",
        2,
        false,
        false
    ),
    (
        empty_bucket_1_creative,
        Fill::Empty,
        "bucket",
        1,
        true,
        false
    ),
    (
        empty_bucket_2_creative,
        Fill::Empty,
        "bucket",
        2,
        true,
        false
    ),
    (
        empty_water_bucket_1_survival,
        Fill::Empty,
        "water_bucket",
        1,
        false,
        false
    ),
    (
        empty_water_bucket_1_creative,
        Fill::Empty,
        "water_bucket",
        1,
        true,
        false
    ),
    (
        empty_lava_bucket_1_survival,
        Fill::Empty,
        "lava_bucket",
        1,
        false,
        false
    ),
    (
        empty_lava_bucket_1_creative,
        Fill::Empty,
        "lava_bucket",
        1,
        true,
        false
    ),
    (
        empty_powder_snow_bucket_1_survival,
        Fill::Empty,
        "powder_snow_bucket",
        1,
        false,
        false
    ),
    (
        empty_powder_snow_bucket_1_creative,
        Fill::Empty,
        "powder_snow_bucket",
        1,
        true,
        false
    ),
    (
        empty_glass_bottle_1_survival,
        Fill::Empty,
        "glass_bottle",
        1,
        false,
        false
    ),
    (
        empty_glass_bottle_2_survival,
        Fill::Empty,
        "glass_bottle",
        2,
        false,
        false
    ),
    (
        empty_glass_bottle_1_creative,
        Fill::Empty,
        "glass_bottle",
        1,
        true,
        false
    ),
    (
        empty_glass_bottle_2_creative,
        Fill::Empty,
        "glass_bottle",
        2,
        true,
        false
    ),
    (
        empty_water_bucket_underwater,
        Fill::Empty,
        "water_bucket",
        1,
        false,
        true
    ),
    (
        empty_lava_bucket_underwater,
        Fill::Empty,
        "lava_bucket",
        1,
        false,
        true
    ),
    (
        empty_powder_snow_bucket_underwater,
        Fill::Empty,
        "powder_snow_bucket",
        1,
        false,
        true
    ),
    (
        water1_bucket_1_survival,
        Fill::Water(1),
        "bucket",
        1,
        false,
        false
    ),
    (
        water1_bucket_2_survival,
        Fill::Water(1),
        "bucket",
        2,
        false,
        false
    ),
    (
        water1_bucket_1_creative,
        Fill::Water(1),
        "bucket",
        1,
        true,
        false
    ),
    (
        water1_bucket_2_creative,
        Fill::Water(1),
        "bucket",
        2,
        true,
        false
    ),
    (
        water1_water_bucket_1_survival,
        Fill::Water(1),
        "water_bucket",
        1,
        false,
        false
    ),
    (
        water1_water_bucket_1_creative,
        Fill::Water(1),
        "water_bucket",
        1,
        true,
        false
    ),
    (
        water1_lava_bucket_1_survival,
        Fill::Water(1),
        "lava_bucket",
        1,
        false,
        false
    ),
    (
        water1_lava_bucket_1_creative,
        Fill::Water(1),
        "lava_bucket",
        1,
        true,
        false
    ),
    (
        water1_powder_snow_bucket_1_survival,
        Fill::Water(1),
        "powder_snow_bucket",
        1,
        false,
        false
    ),
    (
        water1_powder_snow_bucket_1_creative,
        Fill::Water(1),
        "powder_snow_bucket",
        1,
        true,
        false
    ),
    (
        water1_glass_bottle_1_survival,
        Fill::Water(1),
        "glass_bottle",
        1,
        false,
        false
    ),
    (
        water1_glass_bottle_2_survival,
        Fill::Water(1),
        "glass_bottle",
        2,
        false,
        false
    ),
    (
        water1_glass_bottle_1_creative,
        Fill::Water(1),
        "glass_bottle",
        1,
        true,
        false
    ),
    (
        water1_glass_bottle_2_creative,
        Fill::Water(1),
        "glass_bottle",
        2,
        true,
        false
    ),
    (
        water1_water_bucket_underwater,
        Fill::Water(1),
        "water_bucket",
        1,
        false,
        true
    ),
    (
        water1_lava_bucket_underwater,
        Fill::Water(1),
        "lava_bucket",
        1,
        false,
        true
    ),
    (
        water1_powder_snow_bucket_underwater,
        Fill::Water(1),
        "powder_snow_bucket",
        1,
        false,
        true
    ),
    (
        water2_bucket_1_survival,
        Fill::Water(2),
        "bucket",
        1,
        false,
        false
    ),
    (
        water2_bucket_2_survival,
        Fill::Water(2),
        "bucket",
        2,
        false,
        false
    ),
    (
        water2_bucket_1_creative,
        Fill::Water(2),
        "bucket",
        1,
        true,
        false
    ),
    (
        water2_bucket_2_creative,
        Fill::Water(2),
        "bucket",
        2,
        true,
        false
    ),
    (
        water2_water_bucket_1_survival,
        Fill::Water(2),
        "water_bucket",
        1,
        false,
        false
    ),
    (
        water2_water_bucket_1_creative,
        Fill::Water(2),
        "water_bucket",
        1,
        true,
        false
    ),
    (
        water2_lava_bucket_1_survival,
        Fill::Water(2),
        "lava_bucket",
        1,
        false,
        false
    ),
    (
        water2_lava_bucket_1_creative,
        Fill::Water(2),
        "lava_bucket",
        1,
        true,
        false
    ),
    (
        water2_powder_snow_bucket_1_survival,
        Fill::Water(2),
        "powder_snow_bucket",
        1,
        false,
        false
    ),
    (
        water2_powder_snow_bucket_1_creative,
        Fill::Water(2),
        "powder_snow_bucket",
        1,
        true,
        false
    ),
    (
        water2_glass_bottle_1_survival,
        Fill::Water(2),
        "glass_bottle",
        1,
        false,
        false
    ),
    (
        water2_glass_bottle_2_survival,
        Fill::Water(2),
        "glass_bottle",
        2,
        false,
        false
    ),
    (
        water2_glass_bottle_1_creative,
        Fill::Water(2),
        "glass_bottle",
        1,
        true,
        false
    ),
    (
        water2_glass_bottle_2_creative,
        Fill::Water(2),
        "glass_bottle",
        2,
        true,
        false
    ),
    (
        water2_water_bucket_underwater,
        Fill::Water(2),
        "water_bucket",
        1,
        false,
        true
    ),
    (
        water2_lava_bucket_underwater,
        Fill::Water(2),
        "lava_bucket",
        1,
        false,
        true
    ),
    (
        water2_powder_snow_bucket_underwater,
        Fill::Water(2),
        "powder_snow_bucket",
        1,
        false,
        true
    ),
    (
        water3_bucket_1_survival,
        Fill::Water(3),
        "bucket",
        1,
        false,
        false
    ),
    (
        water3_bucket_2_survival,
        Fill::Water(3),
        "bucket",
        2,
        false,
        false
    ),
    (
        water3_bucket_1_creative,
        Fill::Water(3),
        "bucket",
        1,
        true,
        false
    ),
    (
        water3_bucket_2_creative,
        Fill::Water(3),
        "bucket",
        2,
        true,
        false
    ),
    (
        water3_water_bucket_1_survival,
        Fill::Water(3),
        "water_bucket",
        1,
        false,
        false
    ),
    (
        water3_water_bucket_1_creative,
        Fill::Water(3),
        "water_bucket",
        1,
        true,
        false
    ),
    (
        water3_lava_bucket_1_survival,
        Fill::Water(3),
        "lava_bucket",
        1,
        false,
        false
    ),
    (
        water3_lava_bucket_1_creative,
        Fill::Water(3),
        "lava_bucket",
        1,
        true,
        false
    ),
    (
        water3_powder_snow_bucket_1_survival,
        Fill::Water(3),
        "powder_snow_bucket",
        1,
        false,
        false
    ),
    (
        water3_powder_snow_bucket_1_creative,
        Fill::Water(3),
        "powder_snow_bucket",
        1,
        true,
        false
    ),
    (
        water3_glass_bottle_1_survival,
        Fill::Water(3),
        "glass_bottle",
        1,
        false,
        false
    ),
    (
        water3_glass_bottle_2_survival,
        Fill::Water(3),
        "glass_bottle",
        2,
        false,
        false
    ),
    (
        water3_glass_bottle_1_creative,
        Fill::Water(3),
        "glass_bottle",
        1,
        true,
        false
    ),
    (
        water3_glass_bottle_2_creative,
        Fill::Water(3),
        "glass_bottle",
        2,
        true,
        false
    ),
    (
        water3_water_bucket_underwater,
        Fill::Water(3),
        "water_bucket",
        1,
        false,
        true
    ),
    (
        water3_lava_bucket_underwater,
        Fill::Water(3),
        "lava_bucket",
        1,
        false,
        true
    ),
    (
        water3_powder_snow_bucket_underwater,
        Fill::Water(3),
        "powder_snow_bucket",
        1,
        false,
        true
    ),
    (
        lava_bucket_1_survival,
        Fill::Lava,
        "bucket",
        1,
        false,
        false
    ),
    (
        lava_bucket_2_survival,
        Fill::Lava,
        "bucket",
        2,
        false,
        false
    ),
    (lava_bucket_1_creative, Fill::Lava, "bucket", 1, true, false),
    (lava_bucket_2_creative, Fill::Lava, "bucket", 2, true, false),
    (
        lava_water_bucket_1_survival,
        Fill::Lava,
        "water_bucket",
        1,
        false,
        false
    ),
    (
        lava_water_bucket_1_creative,
        Fill::Lava,
        "water_bucket",
        1,
        true,
        false
    ),
    (
        lava_lava_bucket_1_survival,
        Fill::Lava,
        "lava_bucket",
        1,
        false,
        false
    ),
    (
        lava_lava_bucket_1_creative,
        Fill::Lava,
        "lava_bucket",
        1,
        true,
        false
    ),
    (
        lava_powder_snow_bucket_1_survival,
        Fill::Lava,
        "powder_snow_bucket",
        1,
        false,
        false
    ),
    (
        lava_powder_snow_bucket_1_creative,
        Fill::Lava,
        "powder_snow_bucket",
        1,
        true,
        false
    ),
    (
        lava_glass_bottle_1_survival,
        Fill::Lava,
        "glass_bottle",
        1,
        false,
        false
    ),
    (
        lava_glass_bottle_2_survival,
        Fill::Lava,
        "glass_bottle",
        2,
        false,
        false
    ),
    (
        lava_glass_bottle_1_creative,
        Fill::Lava,
        "glass_bottle",
        1,
        true,
        false
    ),
    (
        lava_glass_bottle_2_creative,
        Fill::Lava,
        "glass_bottle",
        2,
        true,
        false
    ),
    (
        lava_water_bucket_underwater,
        Fill::Lava,
        "water_bucket",
        1,
        false,
        true
    ),
    (
        lava_lava_bucket_underwater,
        Fill::Lava,
        "lava_bucket",
        1,
        false,
        true
    ),
    (
        lava_powder_snow_bucket_underwater,
        Fill::Lava,
        "powder_snow_bucket",
        1,
        false,
        true
    ),
    (
        snow1_bucket_1_survival,
        Fill::Snow(1),
        "bucket",
        1,
        false,
        false
    ),
    (
        snow1_bucket_2_survival,
        Fill::Snow(1),
        "bucket",
        2,
        false,
        false
    ),
    (
        snow1_bucket_1_creative,
        Fill::Snow(1),
        "bucket",
        1,
        true,
        false
    ),
    (
        snow1_bucket_2_creative,
        Fill::Snow(1),
        "bucket",
        2,
        true,
        false
    ),
    (
        snow1_water_bucket_1_survival,
        Fill::Snow(1),
        "water_bucket",
        1,
        false,
        false
    ),
    (
        snow1_water_bucket_1_creative,
        Fill::Snow(1),
        "water_bucket",
        1,
        true,
        false
    ),
    (
        snow1_lava_bucket_1_survival,
        Fill::Snow(1),
        "lava_bucket",
        1,
        false,
        false
    ),
    (
        snow1_lava_bucket_1_creative,
        Fill::Snow(1),
        "lava_bucket",
        1,
        true,
        false
    ),
    (
        snow1_powder_snow_bucket_1_survival,
        Fill::Snow(1),
        "powder_snow_bucket",
        1,
        false,
        false
    ),
    (
        snow1_powder_snow_bucket_1_creative,
        Fill::Snow(1),
        "powder_snow_bucket",
        1,
        true,
        false
    ),
    (
        snow1_glass_bottle_1_survival,
        Fill::Snow(1),
        "glass_bottle",
        1,
        false,
        false
    ),
    (
        snow1_glass_bottle_2_survival,
        Fill::Snow(1),
        "glass_bottle",
        2,
        false,
        false
    ),
    (
        snow1_glass_bottle_1_creative,
        Fill::Snow(1),
        "glass_bottle",
        1,
        true,
        false
    ),
    (
        snow1_glass_bottle_2_creative,
        Fill::Snow(1),
        "glass_bottle",
        2,
        true,
        false
    ),
    (
        snow1_water_bucket_underwater,
        Fill::Snow(1),
        "water_bucket",
        1,
        false,
        true
    ),
    (
        snow1_lava_bucket_underwater,
        Fill::Snow(1),
        "lava_bucket",
        1,
        false,
        true
    ),
    (
        snow1_powder_snow_bucket_underwater,
        Fill::Snow(1),
        "powder_snow_bucket",
        1,
        false,
        true
    ),
    (
        snow2_bucket_1_survival,
        Fill::Snow(2),
        "bucket",
        1,
        false,
        false
    ),
    (
        snow2_bucket_2_survival,
        Fill::Snow(2),
        "bucket",
        2,
        false,
        false
    ),
    (
        snow2_bucket_1_creative,
        Fill::Snow(2),
        "bucket",
        1,
        true,
        false
    ),
    (
        snow2_bucket_2_creative,
        Fill::Snow(2),
        "bucket",
        2,
        true,
        false
    ),
    (
        snow2_water_bucket_1_survival,
        Fill::Snow(2),
        "water_bucket",
        1,
        false,
        false
    ),
    (
        snow2_water_bucket_1_creative,
        Fill::Snow(2),
        "water_bucket",
        1,
        true,
        false
    ),
    (
        snow2_lava_bucket_1_survival,
        Fill::Snow(2),
        "lava_bucket",
        1,
        false,
        false
    ),
    (
        snow2_lava_bucket_1_creative,
        Fill::Snow(2),
        "lava_bucket",
        1,
        true,
        false
    ),
    (
        snow2_powder_snow_bucket_1_survival,
        Fill::Snow(2),
        "powder_snow_bucket",
        1,
        false,
        false
    ),
    (
        snow2_powder_snow_bucket_1_creative,
        Fill::Snow(2),
        "powder_snow_bucket",
        1,
        true,
        false
    ),
    (
        snow2_glass_bottle_1_survival,
        Fill::Snow(2),
        "glass_bottle",
        1,
        false,
        false
    ),
    (
        snow2_glass_bottle_2_survival,
        Fill::Snow(2),
        "glass_bottle",
        2,
        false,
        false
    ),
    (
        snow2_glass_bottle_1_creative,
        Fill::Snow(2),
        "glass_bottle",
        1,
        true,
        false
    ),
    (
        snow2_glass_bottle_2_creative,
        Fill::Snow(2),
        "glass_bottle",
        2,
        true,
        false
    ),
    (
        snow2_water_bucket_underwater,
        Fill::Snow(2),
        "water_bucket",
        1,
        false,
        true
    ),
    (
        snow2_lava_bucket_underwater,
        Fill::Snow(2),
        "lava_bucket",
        1,
        false,
        true
    ),
    (
        snow2_powder_snow_bucket_underwater,
        Fill::Snow(2),
        "powder_snow_bucket",
        1,
        false,
        true
    ),
    (
        snow3_bucket_1_survival,
        Fill::Snow(3),
        "bucket",
        1,
        false,
        false
    ),
    (
        snow3_bucket_2_survival,
        Fill::Snow(3),
        "bucket",
        2,
        false,
        false
    ),
    (
        snow3_bucket_1_creative,
        Fill::Snow(3),
        "bucket",
        1,
        true,
        false
    ),
    (
        snow3_bucket_2_creative,
        Fill::Snow(3),
        "bucket",
        2,
        true,
        false
    ),
    (
        snow3_water_bucket_1_survival,
        Fill::Snow(3),
        "water_bucket",
        1,
        false,
        false
    ),
    (
        snow3_water_bucket_1_creative,
        Fill::Snow(3),
        "water_bucket",
        1,
        true,
        false
    ),
    (
        snow3_lava_bucket_1_survival,
        Fill::Snow(3),
        "lava_bucket",
        1,
        false,
        false
    ),
    (
        snow3_lava_bucket_1_creative,
        Fill::Snow(3),
        "lava_bucket",
        1,
        true,
        false
    ),
    (
        snow3_powder_snow_bucket_1_survival,
        Fill::Snow(3),
        "powder_snow_bucket",
        1,
        false,
        false
    ),
    (
        snow3_powder_snow_bucket_1_creative,
        Fill::Snow(3),
        "powder_snow_bucket",
        1,
        true,
        false
    ),
    (
        snow3_glass_bottle_1_survival,
        Fill::Snow(3),
        "glass_bottle",
        1,
        false,
        false
    ),
    (
        snow3_glass_bottle_2_survival,
        Fill::Snow(3),
        "glass_bottle",
        2,
        false,
        false
    ),
    (
        snow3_glass_bottle_1_creative,
        Fill::Snow(3),
        "glass_bottle",
        1,
        true,
        false
    ),
    (
        snow3_glass_bottle_2_creative,
        Fill::Snow(3),
        "glass_bottle",
        2,
        true,
        false
    ),
    (
        snow3_water_bucket_underwater,
        Fill::Snow(3),
        "water_bucket",
        1,
        false,
        true
    ),
    (
        snow3_lava_bucket_underwater,
        Fill::Snow(3),
        "lava_bucket",
        1,
        false,
        true
    ),
    (
        snow3_powder_snow_bucket_underwater,
        Fill::Snow(3),
        "powder_snow_bucket",
        1,
        false,
        true
    ),
);
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_lava_overwrite() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, Fill::Snow(2), "lava_bucket", 1, false, false).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_bucket_partial_rejected() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, Fill::Water(2), "bucket", 2, false, false).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_water_bottle_last() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, Fill::Water(1), "glass_bottle", 1, false, false).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_water_bottle_stack_creative() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, Fill::Water(3), "glass_bottle", 2, true, false).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_underwater_lava_rejected() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, Fill::Water(1), "lava_bucket", 1, false, true).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_underwater_water_allowed() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, Fill::Snow(2), "water_bucket", 1, false, true).await;
}
