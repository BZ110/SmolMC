//! Attacks on block-attached entities: item frames, glow item frames,
//! paintings and leash knots (Awaiting independent validation).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/decoration/BlockAttachedEntity.java`
//!   `skipAttackInteraction(player)`: `!mayInteract` → true, else
//!   `hurtOrSimulate(playerAttack(player), 0.0F)`: the hit is handled inside
//!   the skip check, so a successful hit returns true and `Player.attack`
//!   does nothing more (no attack sound, no ticker reset); a false result
//!   falls through to `Player.attack`, whose second `hurtOrSimulate` is false
//!   again → PLAYER_ATTACK_NODAMAGE. `hurtServer`: `isInvulnerableToBase` →
//!   false; else `kill` + `dropItem(level, source.getEntity())`, true.
//! - `world/entity/decoration/ItemFrame.java` `hurtServer`: not fixed: an
//!   item in the frame (non-explosion source) → `dropItem(.., false)` (only
//!   the item), `entity.item_frame.remove_item`, true; empty → super (kill +
//!   `dropItem`: `entity.item_frame.break`, frame item + content). Fixed →
//!   only BYPASSES_INVULNERABILITY or a creative source reach super, and the
//!   private `dropItem` drops nothing for a fixed frame. A player with
//!   `hasInfiniteMaterials()` (creative) gets no drops. `dropChance` 1.0
//!   (`ItemDropChance` default). DATA_ITEM is index 9 (Entity 0-7,
//!   HangingEntity DATA_DIRECTION 8).
//! - `GlowItemFrame.java`: `entity.glow_item_frame.{break,remove_item}`,
//!   drop item `glow_item_frame`.
//! - `painting/Painting.java` `dropItem`: `entity.painting.break`, then no
//!   item for `hasInfiniteMaterials()`, else a `painting` item.
//! - `LeashFenceKnotEntity.java` `dropItem`: only `item.lead.untied`.
//! - `Entity.java` `isInvulnerableToBase`: `Invulnerable:1b` blocks
//!   non-creative sources.
//! SETUP: a stone wall at x 3 (y 64-65); frames and paintings face west
//!   (`Facing:4b` 3D id / `facing:1b` 2D id) on block (2, 64, 0); the leash
//!   knot sits on an oak fence at (2, 64, 0). Summon positions set `pos` via
//!   `BlockAttachedEntity.setPos` (`BlockPos.containing`).
use super::edge_melee_support::*;
use super::edge_targets_support::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const SPOT: [f64; 3] = [2.5, 64.5, 0.5];
const NODAMAGE: &str = "entity.player.attack.nodamage";

#[derive(Clone, Copy)]
enum Who {
    Survival,
    Creative,
}

async fn setup(b: &Backend, who: Who, kind: &str, nbt: &str) -> (Arena, i32) {
    let f = solo(b, &[]).await;
    if matches!(who, Who::Creative) {
        mode(b, &f.a, NA, "creative").await;
    }
    if kind == "leash_knot" {
        b.set_block([2, 64, 0], "oak_fence", &[]).await;
    } else {
        b.set_block([3, 64, 0], "stone", &[]).await;
        b.set_block([3, 65, 0], "stone", &[]).await;
    }
    b.tick_bulk(1).await;
    let (id, _) = summon(b, &f.a, kind, SPOT, nbt).await;
    (f, id)
}

/// `ItemFrame.DATA_ITEM` (index 9) of `frame` as last sent in `ev`.
fn frame_item(ev: &[Event], frame: i32) -> Option<String> {
    data_values(ev, frame, 9)
        .into_iter()
        .last()
        .map(|v| match v {
            MetaValue::Stack(s) if s.is_empty() => "empty".to_string(),
            MetaValue::Stack(s) => format!("{} x{}", s.name(), s.count),
            other => panic!("frame DATA_ITEM is not a stack: {other:?}"),
        })
}

/// VANILLA: a frame holding a diamond, first hit: only the diamond drops
///   (survival) or vanishes (creative); the frame stays, DATA_ITEM becomes
///   empty, `<frame>.remove_item` plays; the hit is consumed in
///   `skipAttackInteraction` (no attack sound).
/// EXPECT: survival: drops [diamond x1]; creative: no drop. Both: no
///   removal, DATA_ITEM empty, one remove-item sound, no break sound, no
///   attack sounds.
/// DETECTS: frame and item dropped together, creative item duplication,
///   attack sounds for frames.
async fn frame_with_item(b: &Backend, who: Who, kind: &str) {
    let (f, id) = setup(
        b,
        who,
        kind,
        "{Facing:4b,Item:{id:\"minecraft:diamond\",count:1}}",
    )
    .await;
    let ev = hit(b, &f.a, id).await;
    let want: Vec<String> = if matches!(who, Who::Survival) {
        vec!["diamond x1".into()]
    } else {
        vec![]
    };
    assert_eq!(dropped(&ev), want, "{kind}: dropped content");
    assert!(
        !removed(&ev, id),
        "{kind}: the frame stays after its item is knocked out:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        frame_item(&ev, id).as_deref(),
        Some("empty"),
        "{kind}: DATA_ITEM cleared"
    );
    assert_eq!(
        sound_count(&ev, &format!("entity.{kind}.remove_item")),
        1,
        "{kind}: remove-item sound"
    );
    assert_eq!(
        sound_count(&ev, &format!("entity.{kind}.break")),
        0,
        "{kind}: no break sound"
    );
    assert!(
        attack_sounds(&ev).is_empty(),
        "{kind}: the hit is consumed by skipAttackInteraction, got {:?}",
        attack_sounds(&ev)
    );
    f.a.assert_healthy();
}

/// VANILLA: an empty frame is broken by one hit: `<frame>.break`, kill,
///   frame item dropped in survival, nothing in creative.
/// EXPECT: removal, one break sound, drops [<kind> x1] (survival) / none
///   (creative), no attack sounds.
/// DETECTS: frames needing several hits, wrong drop item, creative drops.
async fn empty_frame(b: &Backend, who: Who, kind: &str) {
    let (f, id) = setup(b, who, kind, "{Facing:4b}").await;
    let ev = hit(b, &f.a, id).await;
    assert!(removed(&ev, id), "{kind} removed:\n{}", quiet(&ev));
    assert_eq!(
        sound_count(&ev, &format!("entity.{kind}.break")),
        1,
        "{kind}: break sound"
    );
    let want: Vec<String> = if matches!(who, Who::Survival) {
        vec![format!("{kind} x1")]
    } else {
        vec![]
    };
    assert_eq!(dropped(&ev), want, "{kind}: drops");
    assert!(
        attack_sounds(&ev).is_empty(),
        "no attack sounds, got {:?}",
        attack_sounds(&ev)
    );
    f.a.assert_healthy();
}

/// VANILLA: `Fixed:1b` frame with a diamond. Survival: `canHurtWhenFixed`
///   false → `hurtServer` false → skip false → `Player.attack` →
///   NODAMAGE; frame and item stay. Creative: `canHurtWhenFixed` true →
///   `BlockAttachedEntity.hurtServer` → kill + `dropItem` (break sound; the
///   fixed frame drops nothing, not even its item).
/// EXPECT: survival: `[nodamage]`, no removal, no drop, no frame sound.
///   Creative: removal, one break sound, no drop, no attack sound.
/// DETECTS: fixed frames losing items, creative unable to remove them.
async fn fixed_frame(b: &Backend, who: Who) {
    let (f, id) = setup(
        b,
        who,
        "item_frame",
        "{Facing:4b,Fixed:1b,Item:{id:\"minecraft:diamond\",count:1}}",
    )
    .await;
    let ev = hit(b, &f.a, id).await;
    assert!(
        dropped(&ev).is_empty(),
        "a fixed frame drops nothing: {:?}",
        dropped(&ev)
    );
    match who {
        Who::Survival => {
            assert_eq!(attack_sounds(&ev), vec![NODAMAGE.to_string()]);
            assert!(!removed(&ev, id));
            assert_eq!(
                sound_count(&ev, "entity.item_frame.remove_item")
                    + sound_count(&ev, "entity.item_frame.break"),
                0
            );
        }
        Who::Creative => {
            assert!(
                removed(&ev, id),
                "creative removes a fixed frame:\n{}",
                quiet(&ev)
            );
            assert_eq!(sound_count(&ev, "entity.item_frame.break"), 1);
            assert!(
                attack_sounds(&ev).is_empty(),
                "got {:?}",
                attack_sounds(&ev)
            );
        }
    }
    f.a.assert_healthy();
}

/// VANILLA: `Invulnerable:1b` empty frame, survival: `isInvulnerableToBase`
///   → false in the skip check and again in `Player.attack` → NODAMAGE.
/// EXPECT: `[nodamage]`, no removal, no drop.
/// DETECTS: invulnerable hanging entities broken by players.
async fn invulnerable_frame(b: &Backend) {
    let (f, id) = setup(
        b,
        Who::Survival,
        "item_frame",
        "{Facing:4b,Invulnerable:1b}",
    )
    .await;
    let ev = hit(b, &f.a, id).await;
    assert_eq!(attack_sounds(&ev), vec![NODAMAGE.to_string()]);
    assert!(!removed(&ev, id));
    assert!(dropped(&ev).is_empty());
    f.a.assert_healthy();
}

/// VANILLA: a 1×1 painting (`minecraft:kebab`): one hit kills it,
///   `entity.painting.break`, a `painting` item in survival, none in
///   creative (the sound plays before the `hasInfiniteMaterials` return).
/// EXPECT: removal, one break sound, drops [painting x1] / none, no attack
///   sounds.
/// DETECTS: paintings that need several hits or drop in creative.
async fn painting(b: &Backend, who: Who) {
    let (f, id) = setup(
        b,
        who,
        "painting",
        "{facing:1b,variant:\"minecraft:kebab\"}",
    )
    .await;
    let ev = hit(b, &f.a, id).await;
    assert!(removed(&ev, id), "painting removed:\n{}", quiet(&ev));
    assert_eq!(sound_count(&ev, "entity.painting.break"), 1);
    let want: Vec<String> = if matches!(who, Who::Survival) {
        vec!["painting x1".into()]
    } else {
        vec![]
    };
    assert_eq!(dropped(&ev), want);
    assert!(
        attack_sounds(&ev).is_empty(),
        "got {:?}",
        attack_sounds(&ev)
    );
    f.a.assert_healthy();
}

/// VANILLA: a leash knot on a fence: one hit kills it; `dropItem` only plays
///   `item.lead.untied` (no lead item: the knot itself holds none).
/// EXPECT: removal, one `item.lead.untied`, no drop, no attack sounds.
/// DETECTS: knots dropping leads, knots ignoring attacks.
async fn leash_knot(b: &Backend) {
    let (f, id) = setup(b, Who::Survival, "leash_knot", "{}").await;
    let ev = hit(b, &f.a, id).await;
    assert!(removed(&ev, id), "leash knot removed:\n{}", quiet(&ev));
    assert_eq!(sound_count(&ev, "item.lead.untied"), 1);
    assert!(dropped(&ev).is_empty(), "got {:?}", dropped(&ev));
    assert!(
        attack_sounds(&ev).is_empty(),
        "got {:?}",
        attack_sounds(&ev)
    );
    f.a.assert_healthy();
}

dual_cases! {
    item_frame_hit_drops_only_its_item: frame_with_item(Who::Survival, "item_frame");
    glow_item_frame_hit_drops_only_its_item: frame_with_item(Who::Survival, "glow_item_frame");
    creative_hit_clears_item_frame_without_drop: frame_with_item(Who::Creative, "item_frame");
    empty_item_frame_breaks_with_item: empty_frame(Who::Survival, "item_frame");
    empty_glow_item_frame_breaks_with_item: empty_frame(Who::Survival, "glow_item_frame");
    creative_breaks_empty_item_frame_without_drop: empty_frame(Who::Creative, "item_frame");
    fixed_item_frame_nodamage_in_survival: fixed_frame(Who::Survival);
    creative_removes_fixed_item_frame_without_drop: fixed_frame(Who::Creative);
    invulnerable_item_frame_nodamage: invulnerable_frame();
    painting_breaks_with_item: painting(Who::Survival);
    creative_breaks_painting_without_item: painting(Who::Creative);
    leash_knot_breaks_without_item: leash_knot();
}
