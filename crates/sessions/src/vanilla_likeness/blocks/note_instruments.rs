//! Source-derived note-block instrument and pitch cases. Awaiting independent review.
use super::util::{P, STAND, WEST, face_center, sound_pos, sounds, use_on};
use crate::vanilla_likeness::{
    harness::{Spec, backend::Backend, packets::Cb},
    vanilla,
};
// NoteBlock.setInstrument and Blocks.java instrument declarations; default HARP
// from BlockBehaviour.Properties, wool() gives GUITAR, copper collection picks
// four trumpet instruments by weather state. Pitch and event from triggerEvent.
const BELOW: [i32; 3] = [2, 63, 0];
const ABOVE: [i32; 3] = [2, 65, 0];
fn note_state(instrument: &str, note: i32) -> i32 {
    vanilla::state(
        "note_block",
        &[
            ("instrument", instrument),
            ("note", &note.to_string()),
            ("powered", "false"),
        ],
    )
}
async fn scenario(
    b: &Backend,
    base: &str,
    instrument: &str,
    head: Option<(&str, &str)>,
    old: i32,
    covered: bool,
) {
    let a = b.join("NoteProbe").await;
    b.freeze().await;
    b.move_player(&a, "NoteProbe", STAND, None).await;
    if let Backend::Stock(s) = b {
        let r = s
            .run(
                "gamerule minecraft:random_tick_speed",
                "is currently set to",
            )
            .await;
        if !r.ends_with(" 0") {
            s.run("gamerule minecraft:random_tick_speed 0", "is now set to 0")
                .await;
        }
    }
    b.set_block([2, 62, 0], "stone", &[]).await;
    b.set_block(ABOVE, "air", &[]).await;
    b.set_block(BELOW, "dirt", &[]).await;
    // Deliberately seed harp, then update a vertical neighbor. The exact
    // instrument is a behavior assertion, not a fixture-provided expectation.
    b.set_block(
        P,
        "note_block",
        &[
            ("instrument", "harp"),
            ("note", &old.to_string()),
            ("powered", "false"),
        ],
    )
    .await;
    b.tick(1).await;
    assert_eq!(
        a.st().block(BELOW),
        Some(vanilla::default_state("dirt")),
        "PRECONDITION support block"
    );
    assert_eq!(
        a.st().block(P),
        Some(note_state("harp", old)),
        "PRECONDITION seeded note state"
    );
    // Force two distinct vertical support updates, preserving the pitch.
    let alternate = if base == "stone" {
        "oak_planks"
    } else {
        "stone"
    };
    b.set_block(BELOW, alternate, &[]).await;
    b.tick(1).await;
    assert_eq!(
        a.st().block(BELOW),
        Some(vanilla::default_state(alternate)),
        "PRECONDITION alternate support"
    );
    assert_eq!(
        a.st().block(P),
        Some(note_state(
            if alternate == "stone" {
                "basedrum"
            } else {
                "bass"
            },
            old
        )),
        "vertical support changes instrument and preserves note"
    );
    b.set_block(BELOW, base, &[]).await;
    b.tick(1).await;
    assert_eq!(
        a.st().block(BELOW),
        Some(vanilla::default_state(base)),
        "PRECONDITION restored support"
    );
    assert_eq!(
        a.st().block(P),
        Some(note_state(instrument, old)),
        "selected base instrument"
    );
    let (active, sound) = if let Some((block, inst)) = head {
        b.set_block(ABOVE, block, &[]).await;
        b.tick(1).await;
        assert_eq!(
            a.st().block(ABOVE),
            Some(vanilla::default_state(block)),
            "PRECONDITION top head"
        );
        (
            inst,
            format!(
                "minecraft:block.note_block.imitate.{}",
                if inst == "dragon" {
                    "ender_dragon"
                } else {
                    inst
                }
            ),
        )
    } else {
        if covered {
            b.set_block(ABOVE, "stone", &[]).await;
            b.tick(1).await;
            assert_eq!(
                a.st().block(ABOVE),
                Some(vanilla::default_state("stone")),
                "PRECONDITION cover"
            );
        }
        (
            instrument,
            format!("minecraft:block.note_block.{instrument}"),
        )
    };
    assert_eq!(
        a.st().block(P),
        Some(note_state(active, old)),
        "top instrument precedence or non-head cover preserves base"
    );
    b.set_hotbar0(&a, "NoteProbe", None).await;
    b.refresh_inventory(&a).await;
    assert!(a.st().inventory[36].is_empty(), "PRECONDITION empty hand");
    let mark = a.mark();
    use_on(&a, P, WEST, face_center(WEST), 1);
    b.quiet().await;
    b.tick(2).await;
    let next = (old + 1) % 25;
    assert_eq!(
        a.st().block(P),
        Some(note_state(active, next)),
        "tune advances note exactly once"
    );
    let events = a.events_since(mark);
    let matching: Vec<_> = sounds(&events)
        .into_iter()
        .filter(|s| {
            s.1.strip_prefix("minecraft:")
                .unwrap_or(&s.1)
                .starts_with("block.note_block.")
                && s.3 == sound_pos(P)
        })
        .collect();
    let block_events=events.iter().filter(|e|matches!(e.pkt,Cb::BlockEvent{pos,b0:0,b1:0,block} if pos==P&&block==vanilla::block_id("note_block"))).count();
    if covered && head.is_none() {
        assert!(
            matching.is_empty(),
            "covered base instrument must be silent"
        );
        assert_eq!(block_events, 0, "covered base has no block event");
    } else {
        assert_eq!(
            matching.len(),
            1,
            "exactly one note sound: {matching:?}; all sounds {:?}",
            sounds(&events)
        );
        let s = &matching[0];
        assert_eq!(
            s.1.strip_prefix("minecraft:").unwrap_or(&s.1),
            sound.strip_prefix("minecraft:").unwrap_or(&sound),
            "instrument sound identity"
        );
        assert_eq!(s.2, 2, "records category");
        assert_eq!(s.4, 3.0, "note volume");
        let pitch = if head.is_some() {
            1.0
        } else {
            2.0_f64.powf((next - 12) as f64 / 12.0) as f32
        };
        assert!(
            (s.5 - pitch).abs() < 1e-6,
            "pitch: expected {pitch}, observed {}",
            s.5
        );
        assert_eq!(block_events, 1, "exactly one note block event");
    }
    a.assert_healthy();
}
macro_rules! notes{($(($name:ident,$base:literal,$inst:literal,$old:literal)),* $(,)?)=>{$(#[tokio::test(start_paused=true)]async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$base,$inst,None,$old,false).await;})*};}
macro_rules! top{($(($name:ident,$head:literal,$inst:literal,$old:literal)),* $(,)?)=>{$(#[tokio::test(start_paused=true)]async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,"stone","basedrum",Some(($head,$inst)),$old,false).await;})*};}
macro_rules! covers{($(($name:ident,$base:literal,$inst:literal)),* $(,)?)=>{$(#[tokio::test(start_paused=true)]async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$base,$inst,None,11,true).await;})*};}
include!("note_instruments_rows.rs");
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_trumpet_wrap() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, "copper_block", "trumpet", None, 24, false).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_guitar_pitch() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, "white_wool", "guitar", None, 6, false).await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_head_override() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(
        &b,
        "stone",
        "basedrum",
        Some(("zombie_head", "zombie")),
        23,
        false,
    )
    .await;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_covered_flute() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, "clay", "flute", None, 11, true).await;
}
