//! Spyglass lifecycle, including silent cancellation distinct from release.
//! Awaiting independent validation. No client zoom/rendering or 1200-tick
//! timing asserted: stock freeze does not freeze player doTick.
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
fn flags(c: &Client, id: i32) -> i8 {
    let state = c.st();
    let e = state.entities.get(&id).expect("tracked witness actor");
    match e.meta.get(&8) {
        Some(MetaValue::Byte(v)) => *v,
        None => 0,
        v => panic!("living flags not byte: {v:?}"),
    }
}
fn sounds(c: &Client, m: usize) -> Vec<(String, i32, f32, f32, bool)> {
    c.events_since(m)
        .into_iter()
        .filter_map(|e| match e.pkt {
            Cb::Sound {
                sound,
                inline,
                source,
                volume,
                pitch,
                ..
            } => Some((
                inline.unwrap_or_else(|| vanilla::sound_name(sound).to_owned()),
                source,
                volume,
                pitch,
                true,
            )),
            Cb::SoundEntity {
                sound,
                inline,
                source,
                volume,
                pitch,
                ..
            } => Some((
                inline.unwrap_or_else(|| vanilla::sound_name(sound).to_owned()),
                source,
                volume,
                pitch,
                false,
            )),
            _ => None,
        })
        .filter(|(s, ..)| {
            s.trim_start_matches("minecraft:")
                .starts_with("item.spyglass.")
        })
        .map(|(s, a, b, c, d)| (s.trim_start_matches("minecraft:").to_owned(), a, b, c, d))
        .collect()
}
fn expected(stop: bool) -> Vec<(String, i32, f32, f32, bool)> {
    vec![(
        if stop {
            "item.spyglass.stop_using"
        } else {
            "item.spyglass.use"
        }
        .to_owned(),
        7,
        1.,
        1.,
        true,
    )]
}
async fn begin(b: &Backend, a: &Client, o: &Client, off: bool, sequence: i32) {
    let am = a.mark();
    let om = o.mark();
    a.send(out::use_item(if off { 1 } else { 0 }, sequence, 0., 0.));
    b.quiet().await;
    b.tick(2).await;
    assert_eq!(
        flags(o, a.entity()) & 3,
        if off { 3 } else { 1 },
        "spyglass begins use in exact hand"
    );
    assert_eq!(
        sounds(o, om),
        expected(false),
        "spyglass start positional sound to witness"
    );
    assert!(
        sounds(a, am).is_empty(),
        "actor excluded from predicted spyglass start sound"
    );
}
async fn release(b: &Backend, a: &Client, sequence: i32) {
    a.send(out::player_action(
        out::RELEASE_USE_ITEM,
        [0; 3],
        0,
        sequence,
    ));
    b.quiet().await;
    b.tick(2).await;
}
/// VANILLA: SpyglassItem.use -> Player.playSound (positional, excludes actor),
/// ItemUtils.startUsingInstantly; LivingEntity.startUsingItem flags 1/2.
/// SpyglassItem.releaseUsing -> stopUsing sound; LivingEntity.releaseUsingItem
/// only calls item hook for matching hand item. stopUsingItem alone clears
/// flags with no spyglass hook. handleSetCarriedItem cancels changed mainhand,
/// not offhand. No use animation packet requirement on dedicated server.
async fn scenario(b: &Backend, off: bool, change: Option<i16>, creative: bool) {
    let a = b.join("GlassProbe").await;
    let o = b.join("GlassWitness").await;
    b.freeze().await;
    b.move_player(&a, "GlassProbe", [0.5, 64., 0.5], None).await;
    b.move_player(&o, "GlassWitness", [3.5, 64., 0.5], None)
        .await;
    if creative {
        match b {
            Backend::SmolMc(s) => s.fixture_game_mode(&a, 1).await,
            Backend::Stock(s) => s.gamemode("creative", "GlassProbe").await,
        }
    }
    let slot = if off { 45 } else { 36 };
    let init = [(slot, "spyglass", 1), (37, "stone", 3)];
    match b {
        Backend::SmolMc(s) => s.fixture_inventory(&a, &init).await,
        Backend::Stock(s) => {
            s.clear("GlassProbe").await;
            s.run(
                &format!(
                    "item replace entity GlassProbe {} with minecraft:spyglass 1",
                    if off { "weapon.offhand" } else { "hotbar.0" }
                ),
                "Replaced ",
            )
            .await;
            s.run(
                "item replace entity GlassProbe hotbar.1 with minecraft:stone 3",
                "Replaced ",
            )
            .await;
        }
    }
    a.send(out::set_carried_item(0));
    b.quiet().await;
    b.tick(1).await;
    b.refresh_inventory(&a).await;
    assert_eq!(
        a.st().game_mode,
        Some(if creative { 1 } else { 0 }),
        "PRECONDITION mode"
    );
    assert_inv(&a, &init, None, "PRECONDITION spyglass inventory");
    b.until(&o, 10, "PRECONDITION witness paired", |s| {
        s.entities.contains_key(&a.entity())
    })
    .await;
    assert_eq!(flags(&o, a.entity()) & 1, 0, "PRECONDITION not using");
    begin(b, &a, &o, off, 1).await;
    if let Some(next) = change {
        let am = a.mark();
        let om = o.mark();
        a.send(out::set_carried_item(next));
        b.quiet().await;
        b.tick(2).await;
        let cancels = !off && (1..9).contains(&next);
        assert_eq!(
            flags(&o, a.entity()) & 1,
            if cancels { 0 } else { 1 },
            "selection active flag"
        );
        assert!(
            sounds(&a, am).is_empty() && sounds(&o, om).is_empty(),
            "selection does not call spyglass release hook"
        );
        if cancels {
            let am = a.mark();
            let om = o.mark();
            release(b, &a, 2).await;
            assert_eq!(
                flags(&o, a.entity()) & 1,
                0,
                "release after cancel stays inactive"
            );
            assert!(
                sounds(&a, am).is_empty() && sounds(&o, om).is_empty(),
                "cancelled use does not emit stop sound on later release"
            );
            a.send(out::set_carried_item(0));
            b.quiet().await;
            b.tick(1).await;
            begin(b, &a, &o, off, 3).await;
        }
    }
    let am = a.mark();
    let om = o.mark();
    release(b, &a, 4).await;
    assert_eq!(flags(&o, a.entity()) & 1, 0, "release clears active flag");
    assert_eq!(
        sounds(&o, om),
        expected(true),
        "explicit release emits stop sound exactly once"
    );
    assert!(sounds(&a, am).is_empty(), "actor excluded from stop sound");
    let am = a.mark();
    let om = o.mark();
    release(b, &a, 5).await;
    assert!(
        sounds(&o, om).is_empty() && sounds(&a, am).is_empty(),
        "duplicate release no sound"
    );
    b.refresh_inventory(&a).await;
    assert_inv(
        &a,
        &init,
        None,
        "spyglass lifecycle preserves exact inventory",
    );
    a.assert_healthy();
    o.assert_healthy();
}
macro_rules! cases{($(($name:ident,$off:literal,$change:expr,$creative:literal)),* $(,)?)=>{$(#[tokio::test(start_paused=true)]async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$off,$change,$creative).await;})*};}
cases! {(main_survival_release,false,None,false),(off_survival_release,true,None,false),(main_creative_release,false,None,true),(off_creative_release,true,None,true),(main_selection_cancels,false,Some(8),false),(off_selection_persists,true,Some(8),false),(main_same_persists,false,Some(0),false),(main_invalid_persists,false,Some(i16::MAX),false),(main_creative_selection_cancels,false,Some(1),true),(off_creative_selection_persists,true,Some(1),true)}
macro_rules! stock{($(($name:ident,$off:literal,$change:expr,$creative:literal)),* $(,)?)=>{$(#[tokio::test]#[ignore="needs live stock 26.3"]async fn $name(){let b=Backend::stock("smolmc-flat").await;scenario(&b,$off,$change,$creative).await;})*};}
stock! {(stock_main_release,false,None,false),(stock_main_cancel,false,Some(8),false),(stock_off_creative_persists,true,Some(1),true)}
