//! Awaiting independent validation. Compostable registry/provider branches.
use super::util::{P, STAND, UP};
use crate::vanilla_likeness::{
    harness::{
        Client, Spec,
        backend::Backend,
        packets::{Cb, out},
    },
    items::{assert_inv, item_entities, item_spawns},
    vanilla,
};
const ABOVE: [i32; 3] = [2, 65, 0];
fn state(n: u8) -> i32 {
    vanilla::state("composter", &[("level", &n.to_string())])
}
fn level(a: &Client, n: u8, why: &str) {
    assert_eq!(
        a.st().block(P),
        Some(state(n)),
        "{why}: composter exact level {n}"
    );
}
fn fill_events(a: &Client, m: usize) -> Vec<i32> {
    a.events_since(m)
        .into_iter()
        .filter_map(|e| match e.pkt {
            Cb::LevelEvent {
                kind: 1500,
                pos,
                data,
                ..
            } if pos == P => Some(data),
            _ => None,
        })
        .collect()
}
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
async fn prep(
    b: &Backend,
    a: &Client,
    initial: u8,
    held: Option<(&'static str, i32)>,
    creative: bool,
    off: bool,
) {
    let name = "CompostProbe";
    if creative {
        match b {
            Backend::SmolMc(s) => s.fixture_game_mode(a, 1).await,
            Backend::Stock(s) => s.gamemode("creative", name).await,
        }
    }
    b.move_player(a, name, STAND, None).await;
    b.set_block([2, 63, 0], "stone", &[]).await;
    b.set_block(ABOVE, "air", &[]).await;
    b.set_block(P, "composter", &[("level", &initial.to_string())])
        .await;
    let init: Vec<_> = held
        .into_iter()
        .map(|(it, n)| (if off { 45 } else { 36 }, it, n))
        .collect();
    match b {
        Backend::SmolMc(s) => s.fixture_inventory(a, &init).await,
        Backend::Stock(s) => {
            s.clear(name).await;
            if let Some((it, n)) = held {
                s.run(
                    &format!(
                        "item replace entity {name} {} with minecraft:{it} {n}",
                        if off { "weapon.offhand" } else { "hotbar.0" }
                    ),
                    "Replaced ",
                )
                .await;
            }
        }
    }
    a.send(out::set_carried_item(0));
    b.quiet().await;
    b.tick(1).await;
    b.refresh_inventory(a).await;
    assert_eq!(
        a.st().game_mode,
        Some(if creative { 1 } else { 0 }),
        "PRECONDITION mode"
    );
    assert_inv(a, &init, None, "PRECONDITION exact compost inventory");
    level(a, initial, "PRECONDITION");
    assert_eq!(
        a.st().block(ABOVE),
        Some(vanilla::default_state("air")),
        "PRECONDITION empty adjacent position"
    );
    a.assert_healthy();
}
async fn click(b: &Backend, a: &Client, off: bool, seq: i32) -> usize {
    let m = a.mark();
    a.send(out::use_item_on(
        if off { 1 } else { 0 },
        P,
        i32::from(UP),
        [0.125, 1., 0.5],
        false,
        seq,
    ));
    b.quiet().await;
    b.tick(1).await;
    assert!(
        a.events_since(m)
            .iter()
            .any(|e| matches!(e.pkt,Cb::BlockChangedAck{sequence}if sequence>=seq)),
        "PRECONDITION acknowledged use"
    );
    a.assert_healthy();
    m
}
/// VANILLA: Items.java installs Compostable layers components. Each matching
/// context_int_provider/compostable provider either always returns 1 or
/// returns 1 for block state level=0 (exact matching condition). At levels
/// 1..6, nonconstant providers return 0 or 1; no statistical guarantee from
/// one sample. ComposterBlock.useItemOn consumes one irrespective of chance,
/// emits level event 1500 with data=1 iff state changes. ItemStack.consume
/// skips infinite materials. No client-local handleFill sound assertion.
async fn first(b: &Backend, item: &'static str, off: bool, creative: bool) {
    let a = b.join("CompostProbe").await;
    b.freeze().await;
    prep(b, &a, 0, Some((item, 1)), creative, off).await;
    let m = click(b, &a, off, 1).await;
    level(&a, 1, "guaranteed first-layer composting");
    assert_eq!(
        fill_events(&a, m),
        vec![1],
        "one successful compost level event"
    );
    assert_eq!(
        a.st().block(ABOVE),
        Some(vanilla::default_state("air")),
        "composting not adjacent placement"
    );
    b.refresh_inventory(&a).await;
    let expected: Vec<_> = if creative {
        vec![(if off { 45 } else { 36 }, item, 1)]
    } else {
        vec![]
    };
    assert_inv(&a, &expected, None, "exact first-layer cost");
    assert!(
        item_spawns(&a.events_since(m)).is_empty(),
        "insertion no drop"
    );
    a.assert_healthy();
}
macro_rules! rows{($($name:ident:$item:literal;)+)=>{$(#[tokio::test(start_paused=true)]async fn $name(){let b=Backend::smolmc(Spec::survival()).await;first(&b,$item,false,false).await;})+};}
include!("compost_rows.rs");
/// At partial levels, the random provider may yield either zero or one.
/// Never count a single accepted random outcome as distribution verification.
/// Test exact event correspondence, inventory cost and no adjacent placement.
async fn partial(
    b: &Backend,
    item: &'static str,
    initial: u8,
    always: bool,
    off: bool,
    creative: bool,
) {
    let a = b.join("CompostProbe").await;
    b.freeze().await;
    prep(b, &a, initial, Some((item, 1)), creative, off).await;
    let m = click(b, &a, off, 1).await;
    let got = a.st().block(P);
    let increased = got == Some(state(initial + 1));
    if always {
        assert!(increased, "constant provider must add exactly one layer");
    } else {
        assert!(
            got == Some(state(initial)) || increased,
            "random provider must add zero or one layer, got {got:?}"
        );
    }
    assert_eq!(
        fill_events(&a, m),
        vec![i32::from(increased)],
        "fill event reports actual state change"
    );
    b.refresh_inventory(&a).await;
    let expected: Vec<_> = if creative {
        vec![(if off { 45 } else { 36 }, item, 1)]
    } else {
        vec![]
    };
    assert_inv(
        &a,
        &expected,
        None,
        "partial compost consumes even when no layer added, except creative",
    );
    assert_eq!(
        a.st().block(ABOVE),
        Some(vanilla::default_state("air")),
        "no adjacent placement"
    );
    a.assert_healthy();
}
macro_rules! partial_rows{($(($name:ident,$item:literal,$n:literal,$always:literal,$off:literal,$creative:literal)),* $(,)?)=>{$(#[tokio::test(start_paused=true)]async fn $name(){let b=Backend::smolmc(Spec::survival()).await;partial(&b,$item,$n,$always,$off,$creative).await;})*};}
partial_rows! {(pie_l1,"pumpkin_pie",1,true,false,false),(pie_l2,"pumpkin_pie",2,true,false,false),(pie_l3,"pumpkin_pie",3,true,false,false),(pie_l4,"pumpkin_pie",4,true,false,false),(pie_l5,"pumpkin_pie",5,true,false,false),(pie_l6,"pumpkin_pie",6,true,false,false),(cake_l6_off,"cake",6,true,true,false),(pie_l6_creative,"pumpkin_pie",6,true,true,true),(low_partial,"wheat_seeds",3,false,false,false),(low_medium_partial,"melon_slice",3,false,true,false),(medium_partial,"apple",3,false,false,false),(medium_high_partial,"bread",3,false,true,false),(random_creative,"wheat_seeds",6,false,true,true)}
/// Level7 rejects further composting before its 20-tick deadline; level8
/// useWithoutItem extracts one bone meal without consuming held compostable.
/// Use authoritative world step on stock; do not infer player tick cadence.
async fn ready(b: &Backend, off: bool, creative: bool) {
    let a = b.join("CompostProbe").await;
    b.freeze().await;
    prep(b, &a, 6, Some(("pumpkin_pie", 3)), creative, off).await;
    let slot = if off { 45 } else { 36 };
    let initial = if creative { 3 } else { 2 };
    // Establish scheduling origin while the world is frozen, before stepping.
    let origin = if let Backend::Stock(s) = b {
        Some(s.game_time().await)
    } else {
        None
    };
    let mark = a.mark();
    a.send(out::use_item_on(
        if off { 1 } else { 0 },
        P,
        i32::from(UP),
        [0.125, 1., 0.5],
        false,
        1,
    ));
    b.quiet().await;
    level(&a, 7, "first accepted level6 to7");
    assert_eq!(
        fill_events(&a, mark),
        vec![1],
        "level7 successful fill event"
    );
    if let (Backend::Stock(s), Some(t)) = (b, origin) {
        assert_eq!(
            s.game_time().await,
            t,
            "PRECONDITION insertion did not step world"
        );
    }
    b.refresh_inventory(&a).await;
    assert_inv(
        &a,
        &[(slot, "pumpkin_pie", initial)],
        None,
        "first fill cost",
    ); // +1 world tick
    let m = click(b, &a, off, 2).await;
    level(&a, 7, "not-ready rejects compostable");
    assert!(fill_events(&a, m).is_empty(), "level7 no fill event");
    b.refresh_inventory(&a).await;
    assert_inv(
        &a,
        &[(slot, "pumpkin_pie", initial)],
        None,
        "level7 no cost",
    ); // +2, total3
    let m = a.mark();
    b.tick_bulk(16).await;
    level(&a, 7, "level7 before tick20");
    assert!(
        sound(&a, m, "block.composter.ready").is_empty(),
        "no premature ready sound"
    );
    if let (Backend::Stock(s), Some(t)) = (b, origin) {
        assert_eq!(
            s.game_time().await,
            t + 19,
            "PRECONDITION exact scheduler origin plus19"
        );
    }
    b.tick(1).await;
    level(&a, 8, "level8 exact scheduled tick20");
    assert_eq!(
        sound(&a, m, "block.composter.ready"),
        vec![(4, 1., 1., true)],
        "exact ready positional sound"
    );
    assert!(
        item_entities(&a).is_empty(),
        "PRECONDITION no prior item entities"
    );
    // At level8 main-hand compostable falls through to useWithoutItem. For
    // offhand, vanilla pipeline only invokes useWithoutItem for MAIN_HAND;
    // send main hand (empty) explicitly, keeping the offhand compostable.
    let m = click(b, &a, false, 3).await;
    level(&a, 0, "ready extraction resets level");
    assert_eq!(
        sound(&a, m, "block.composter.empty"),
        vec![(4, 1., 1., true)],
        "exact extract sound"
    );
    assert!(fill_events(&a, m).is_empty(), "extract no fill event");
    let entities = item_entities(&a);
    assert_eq!(entities.len(), 1, "one extracted item entity");
    assert_eq!(
        (&*entities[0].1, entities[0].2),
        ("bone_meal", 1),
        "one bone meal"
    );
    b.refresh_inventory(&a).await;
    assert_inv(
        &a,
        &[(slot, "pumpkin_pie", initial)],
        None,
        "extraction does not consume held compostable",
    );
    a.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn ready_main() {
    let b = Backend::smolmc(Spec::survival()).await;
    ready(&b, false, false).await;
}
#[tokio::test(start_paused = true)]
async fn ready_off() {
    let b = Backend::smolmc(Spec::survival()).await;
    ready(&b, true, false).await;
}
#[tokio::test(start_paused = true)]
async fn ready_creative() {
    let b = Backend::smolmc(Spec::survival()).await;
    ready(&b, false, true).await;
}
macro_rules! stock{($(($name:ident,$item:literal,$off:literal,$creative:literal)),* $(,)?)=>{$(#[tokio::test]#[ignore="needs live stock 26.3"]async fn $name(){let b=Backend::stock("smolmc-flat").await;first(&b,$item,$off,$creative).await;})*};}
stock! {(stock_low,"wheat_seeds",false,false),(stock_low_medium,"melon_slice",false,false),(stock_medium,"apple",false,false),(stock_medium_high,"bread",true,false),(stock_constant_creative,"cake",true,true)}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_partial_low() {
    let b = Backend::stock("smolmc-flat").await;
    partial(&b, "wheat_seeds", 3, false, false, false).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_ready_main() {
    let b = Backend::stock("smolmc-flat").await;
    ready(&b, false, false).await;
}
