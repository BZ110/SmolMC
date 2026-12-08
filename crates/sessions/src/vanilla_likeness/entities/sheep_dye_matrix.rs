//! Awaiting independent validation: full dye registry, hands, modes and
//! sheep metadata/sound replication. No client rendering assertions.
use crate::vanilla_likeness::{
    harness::{
        Client, Spec,
        backend::Backend,
        packets::{Cb, MetaValue, out},
    },
    items::{Slot3, assert_inv},
    vanilla,
};
const DYE_SOUND: &str = "item.dye.use";
fn wool(c: &Client, id: i32) -> i8 {
    let s = c.st();
    let e = s.entities.get(&id).expect("PRECONDITION tracked sheep");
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
fn dye_sounds(c: &Client, m: usize, id: i32) -> Vec<(i32, i32, f32, f32)> {
    c.events_since(m)
        .into_iter()
        .filter_map(|e| match e.pkt {
            Cb::SoundEntity {
                sound,
                inline,
                source,
                id: who,
                volume,
                pitch,
                ..
            } if inline
                .as_deref()
                .unwrap_or_else(|| vanilla::sound_name(sound))
                .trim_start_matches("minecraft:")
                == DYE_SOUND =>
            {
                Some((who, source, volume, pitch))
            }
            // The source specifically sends SoundEntity, not a positional packet.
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
                == DYE_SOUND =>
            {
                Some((!id, source, volume, pitch))
            }
            _ => None,
        })
        .collect()
}
async fn use_dye(b: &Backend, a: &Client, id: i32, off: bool) {
    a.send(out::interact(
        id,
        if off { 1 } else { 0 },
        [0.0, 0.5, 0.0],
        false,
    ));
    b.quiet().await;
    b.tick(2).await;
    b.refresh_inventory(a).await;
    a.assert_healthy();
}
async fn put_dye(b: &Backend, a: &Client, dye: &'static str, off: bool) -> Vec<Slot3> {
    let name = "DyeProbe";
    let slot = if off { 45 } else { 36 };
    let init = vec![(slot, dye, 3), (37, "stone", 2)];
    match b {
        Backend::SmolMc(s) => s.fixture_inventory(a, &init).await,
        Backend::Stock(s) => {
            s.clear(name).await;
            s.run(
                &format!(
                    "item replace entity {name} {} with minecraft:{dye} 3",
                    if off { "weapon.offhand" } else { "hotbar.0" }
                ),
                "Replaced ",
            )
            .await;
            s.run(
                &format!("item replace entity {name} hotbar.1 with minecraft:stone 2"),
                "Replaced ",
            )
            .await;
        }
    }
    a.send(out::set_carried_item(if off { 1 } else { 0 }));
    b.quiet().await;
    b.tick(1).await;
    b.refresh_inventory(a).await;
    assert_inv(a, &init, None, "PRECONDITION dye in exact hand");
    init
}
/// VANILLA: DyeColor.java id, Items.DYE / ColorCollection.registerItems,
/// DyeItem.interactLivingEntity, Sheep.getColor/setColor/isSheared,
/// Player.interactOn creative clones stack before item interaction.
/// ServerLevel.playSeededSound(except,Entity,..) sends SoundEntity to others;
/// SoundSource.PLAYERS ordinal 7, SoundEvents.DYE_USE.
/// EXPECT: exact dye id in low four wool bits, one item spent in survival,
/// none in creative, exact peer sound, actor excluded; repeat same dye no-op.
/// DETECTS: color mix-up, wrong hand, creative consumption, wrong replication,
/// repeated dye loss. LIMITS: adult unsheared sheep; white starts from black
/// using separately checked setup interaction. Default wool metadata 0 is
/// omitted at pairing by SynchedEntityData.getNonDefaultValues.
async fn scenario(b: &Backend, dye: &'static str, color: i8, off: bool, creative: bool) {
    let name = "DyeProbe";
    let a = b.join(name).await;
    let o = b.join("DyeWitness").await;
    b.freeze().await;
    b.move_player(&a, name, [0.5, 64.0, 0.5], None).await;
    b.move_player(&o, "DyeWitness", [0.5, 64.0, 3.5], None)
        .await;
    if creative {
        match b {
            Backend::SmolMc(s) => s.fixture_game_mode(&a, 1).await,
            Backend::Stock(s) => s.gamemode("creative", name).await,
        }
    }
    assert_eq!(
        a.st().game_mode,
        Some(if creative { 1 } else { 0 }),
        "PRECONDITION game mode"
    );
    let id = b.summon_mob(&a, "sheep", [2.5, 64.0, 0.5]).await;
    b.until(&o, 8, "PRECONDITION witness tracks sheep", |s| {
        s.entities.contains_key(&id)
    })
    .await;
    assert_eq!(wool(&a, id) & 31, 0, "PRECONDITION white unsheared sheep");
    assert_eq!(wool(&o, id) & 31, 0, "PRECONDITION witness white sheep");
    if color == 0 {
        put_dye(b, &a, "black_dye", off).await;
        use_dye(b, &a, id, off).await;
        assert_eq!(
            wool(&a, id) & 31,
            15,
            "PRECONDITION black setup for white target"
        );
        assert_eq!(wool(&o, id) & 31, 15, "PRECONDITION witness black setup");
    }
    let mut expected = put_dye(b, &a, dye, off).await;
    let am = a.mark();
    let om = o.mark();
    use_dye(b, &a, id, off).await;
    assert_eq!(
        wool(&a, id) & 31,
        color,
        "target dye exact color and preserved unsheared flag"
    );
    assert_eq!(wool(&o, id) & 31, color, "witness exact dye metadata");
    if !creative {
        expected[0].2 -= 1;
    }
    assert_inv(
        &a,
        &expected,
        None,
        "dye exact cost and unchanged other hand",
    );
    assert_eq!(
        dye_sounds(&o, om, id),
        vec![(id, 7, 1.0, 1.0)],
        "witness exact dye entity sound"
    );
    assert!(
        dye_sounds(&a, am, id).is_empty(),
        "actor excluded from predicted dye sound"
    );
    let am = a.mark();
    let om = o.mark();
    use_dye(b, &a, id, off).await;
    assert_eq!(wool(&a, id) & 31, color, "same-color retry leaves color");
    assert_eq!(wool(&o, id) & 31, color, "same-color retry witness");
    assert_inv(&a, &expected, None, "same-color retry no cost");
    assert!(
        dye_sounds(&o, om, id).is_empty() && dye_sounds(&a, am, id).is_empty(),
        "same-color retry no dye sound"
    );
    a.assert_healthy();
    o.assert_healthy();
}
macro_rules! cases {($($name:ident:$dye:literal,$color:literal,$off:literal,$creative:literal;)+)=>{
    $(#[tokio::test(start_paused=true)] async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$dye,$color,$off,$creative).await;})+
};}
include!("sheep_dye_rows.rs");
macro_rules! stock {
    ($name:ident,$dye:literal,$color:literal,$off:literal,$creative:literal) => {
        #[tokio::test]
        #[ignore = "needs live stock 26.3"]
        async fn $name() {
            let b = Backend::stock("smolmc-flat").await;
            scenario(&b, $dye, $color, $off, $creative).await;
        }
    };
}
stock!(stock_white_survival_main, "white_dye", 0, false, false);
stock!(stock_blue_survival_off, "blue_dye", 11, true, false);
stock!(stock_red_creative_main, "red_dye", 14, false, true);
stock!(stock_black_creative_off, "black_dye", 15, true, true);

/// Separately observe the rejection branch so positional-vs-entity sound
/// mismatch in the earlier success scenario cannot mask repeat rejection.
/// Positive dye is checked via exact metadata and cost, not packet type.
/// DyeItem.interactLivingEntity checks sheep.isAlive && !isSheared and
/// existing color != target. Sheep.shear sets bit 16 without changing color.
/// Fresh sheep, no random AI dependency: actual shearing is precondition.
async fn reject_scenario(b: &Backend, off: bool, creative: bool, sheared: bool) {
    let a = b.join("DyeProbe").await;
    let o = b.join("DyeWitness").await;
    b.freeze().await;
    b.move_player(&a, "DyeProbe", [0.5, 64., 0.5], None).await;
    b.move_player(&o, "DyeWitness", [0.5, 64., 3.5], None).await;
    if creative {
        match b {
            Backend::SmolMc(s) => s.fixture_game_mode(&a, 1).await,
            Backend::Stock(s) => s.gamemode("creative", "DyeProbe").await,
        }
    }
    assert_eq!(
        a.st().game_mode,
        Some(if creative { 1 } else { 0 }),
        "PRECONDITION dye rejection mode"
    );
    let id = b.summon_mob(&a, "sheep", [2.5, 64., 0.5]).await;
    b.until(&o, 8, "PRECONDITION paired sheep", |st| {
        st.entities.contains_key(&id)
    })
    .await;
    assert_eq!(wool(&a, id) & 31, 0, "PRECONDITION unsheared white");
    assert_eq!(wool(&o, id) & 31, 0, "PRECONDITION witness unsheared white");
    let mut expected = put_dye(b, &a, "red_dye", off).await;
    use_dye(b, &a, id, off).await;
    assert_eq!(wool(&a, id) & 31, 14, "PRECONDITION positive red dye");
    assert_eq!(wool(&o, id) & 31, 14, "PRECONDITION witness red dye");
    if !creative {
        expected[0].2 -= 1;
    }
    assert_inv(&a, &expected, None, "PRECONDITION positive dye cost");
    let target = if sheared {
        b.set_hotbar0(&a, "DyeProbe", Some(("shears", 1))).await;
        a.send(out::set_carried_item(0));
        b.quiet().await;
        b.tick(1).await;
        b.refresh_inventory(&a).await;
        assert_inv(&a, &[(36, "shears", 1)], None, "PRECONDITION shears held");
        use_dye(b, &a, id, false).await;
        assert_eq!(wool(&a, id) & 31, 30, "PRECONDITION red sheep sheared");
        assert_eq!(
            wool(&o, id) & 31,
            30,
            "PRECONDITION witness red sheep sheared"
        );
        expected = put_dye(b, &a, "blue_dye", off).await;
        30
    } else {
        14
    };
    let am = a.mark();
    let om = o.mark();
    use_dye(b, &a, id, off).await;
    assert_eq!(
        wool(&a, id) & 31,
        target,
        "rejected dye preserves exact wool state"
    );
    assert_eq!(
        wool(&o, id) & 31,
        target,
        "rejected dye witness preserves wool state"
    );
    assert_inv(&a, &expected, None, "rejected dye consumes nothing");
    assert!(
        dye_sounds(&a, am, id).is_empty() && dye_sounds(&o, om, id).is_empty(),
        "rejected dye plays no dye sound"
    );
    a.assert_healthy();
    o.assert_healthy();
}
macro_rules! reject_rows{($(($name:ident,$off:literal,$creative:literal,$sheared:literal)),* $(,)?)=>{$(#[tokio::test(start_paused=true)]async fn $name(){let b=Backend::smolmc(Spec::survival()).await;reject_scenario(&b,$off,$creative,$sheared).await;})*};}
reject_rows! {(reject_same_main_survival,false,false,false),(reject_same_off_survival,true,false,false),(reject_same_main_creative,false,true,false),(reject_same_off_creative,true,true,false),(reject_sheared_main_survival,false,false,true),(reject_sheared_off_survival,true,false,true),(reject_sheared_main_creative,false,true,true),(reject_sheared_off_creative,true,true,true)}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_reject_same() {
    let b = Backend::stock("smolmc-flat").await;
    reject_scenario(&b, true, false, false).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_reject_sheared() {
    let b = Backend::stock("smolmc-flat").await;
    reject_scenario(&b, false, true, true).await;
}
