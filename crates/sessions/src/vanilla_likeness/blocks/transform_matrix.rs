//! Exact-state block transformer candidates; Awaiting independent validation.
use super::util::{P, SOURCE_BLOCKS, STAND, UP, face_center, sound_pos, sounds, use_on};
use crate::vanilla_likeness::{
    combat::slot_damage,
    harness::{Spec, backend::Backend},
    vanilla,
};

/// VANILLA: data/minecraft/block_transformer/axe.json, CopyPropertiesProvider.getState,
/// core/component/BlockTransformer.transformBlock. Exact axis preservation, one wear,
/// sound sent to nearby observer (excluding actor). Fresh tools, no enchantments.
async fn scenario(b: &Backend, src: &str, dst: &str, axis: &str, sound: &str) {
    let a = b.join("TransformActor").await;
    let o = b.join("TransformWatch").await;
    b.freeze().await;
    if let Backend::Stock(s) = b {
        let rule = s
            .run(
                "gamerule minecraft:random_tick_speed",
                "is currently set to",
            )
            .await;
        if !rule.ends_with(" 0") {
            s.run("gamerule minecraft:random_tick_speed 0", "is now set to 0")
                .await;
        }
        assert!(
            s.run(
                "gamerule minecraft:random_tick_speed",
                "is currently set to"
            )
            .await
            .ends_with(" 0")
        );
    }
    b.move_player(&a, "TransformActor", STAND, None).await;
    b.move_player(&o, "TransformWatch", [0.5, 64.0, 3.5], None)
        .await;
    b.set_hotbar0(&a, "TransformActor", Some(("diamond_axe", 1)))
        .await;
    b.refresh_inventory(&a).await;
    let props = [("axis", axis)];
    let props = if axis.is_empty() { &[][..] } else { &props[..] };
    b.set_block(P, src, props).await;
    b.tick(1).await;
    let initial = vanilla::state(src, props);
    for c in [&a, &o] {
        assert_eq!(
            c.st().block(P),
            Some(initial),
            "PRECONDITION exact source state {src} {axis}"
        );
    }
    assert_eq!(
        a.st().inventory[36].name(),
        "diamond_axe",
        "PRECONDITION held tool"
    );
    assert_eq!(slot_damage(&a, 36), Some(0), "PRECONDITION fresh tool");
    let am = a.mark();
    let om = o.mark();
    use_on(&a, P, UP, face_center(UP), 1);
    b.quiet().await;
    b.tick(2).await;
    let expected = vanilla::state(dst, props);
    for c in [&a, &o] {
        assert_eq!(
            c.st().block(P),
            Some(expected),
            "transformation {src} -> {dst} axis={axis}"
        );
    }
    b.refresh_inventory(&a).await;
    assert_eq!(a.st().inventory[36].name(), "diamond_axe", "tool retained");
    assert_eq!(slot_damage(&a, 36), Some(1), "transformation durability");
    let matching = |events: &[crate::vanilla_likeness::harness::Event]| -> Vec<_> {
        sounds(events)
            .into_iter()
            .filter(|s| {
                s.1.strip_prefix("minecraft:").unwrap_or(&s.1)
                    == sound.strip_prefix("minecraft:").unwrap_or(sound)
            })
            .collect()
    };
    let heard = matching(&o.events_since(om));
    assert_eq!(
        heard.len(),
        1,
        "observer must hear one transformation sound: {heard:?}"
    );
    assert_eq!(heard[0].2, SOURCE_BLOCKS, "sound category");
    assert_eq!(heard[0].3, sound_pos(P), "sound position");
    assert!(
        matching(&a.events_since(am)).is_empty(),
        "actor excluded from transformation sound"
    );
    a.assert_healthy();
    o.assert_healthy();
}
macro_rules! axis_cases {($($name:ident: $src:literal,$dst:literal,$axis:literal,$sound:literal;)+)=>{
    $(#[tokio::test(start_paused=true)] async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$src,$dst,$axis,$sound).await;})+
};}
include!("transform_matrix_rows.rs");
macro_rules! stock_case {
    ($name:ident,$src:literal,$dst:literal,$axis:literal,$sound:literal) => {
        #[tokio::test]
        #[ignore = "needs live stock 26.3"]
        async fn $name() {
            let b = Backend::stock("smolmc-flat").await;
            scenario(&b, $src, $dst, $axis, $sound).await;
        }
    };
}
stock_case!(
    stock_strip_oak_x,
    "oak_log",
    "stripped_oak_log",
    "x",
    "minecraft:item.axe.strip"
);
stock_case!(
    stock_strip_bamboo_z,
    "bamboo_block",
    "stripped_bamboo_block",
    "z",
    "minecraft:item.axe.strip"
);
stock_case!(
    stock_scrape_copper,
    "oxidized_copper",
    "weathered_copper",
    "",
    "minecraft:item.axe.scrape"
);
stock_case!(
    stock_wax_off,
    "waxed_exposed_cut_copper",
    "exposed_cut_copper",
    "",
    "minecraft:item.axe.wax_off"
);
