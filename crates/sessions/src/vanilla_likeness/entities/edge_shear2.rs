//! G10, M43 and the bogged part of M44. Awaiting validation.
//!
//! Source paths below are relative to unz/net/minecraft. The data paths are
//! relative to unz/data/minecraft. Both backends use the same scenario.

use super::edge_tame2_support::{
    added, dual, inventory, meta, paired_meta, poke, rig, set_creative, slot, sounds_named, steps,
    summon_wait_trim,
};
use super::edge_tax_equine_support::meta_reports;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP: &str = "ShearProbe";
// NoGravity keeps the subject off the snow layer. NoAI disables wandering.
// Entity.java:2359,1639 and Mob.java:459,1422. The actor stands two blocks
// away at (8.5,64,8.5), within normal interaction and sound range.
const AT: [f64; 3] = [8.5, 65.0, 10.5];
const FIXTURE: &str = "{NoAI:1b,NoGravity:1b,Invulnerable:1b}";

#[derive(Clone, Copy)]
enum Subject {
    Snow,
    Bogged,
}

impl Subject {
    fn kind(self) -> &'static str {
        match self {
            Self::Snow => "snow_golem",
            Self::Bogged => "bogged",
        }
    }

    fn spent(self) -> MetaValue {
        match self {
            Self::Snow => MetaValue::Byte(0),
            Self::Bogged => MetaValue::Bool(true),
        }
    }

    fn loaded_spent(self) -> &'static str {
        match self {
            Self::Snow => "{NoAI:1b,NoGravity:1b,Invulnerable:1b,Pumpkin:0b}",
            Self::Bogged => "{NoAI:1b,NoGravity:1b,Invulnerable:1b,sheared:1b}",
        }
    }

    fn sound(self) -> &'static str {
        match self {
            Self::Snow => "entity.snow_golem.shear",
            Self::Bogged => "entity.bogged.shear",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Fresh,
    LastUse,
    Creative,
}

fn assert_hand(c: &Client, expected: &str, damage: i32, phase: &str) {
    let held = slot(c, 36);
    assert_eq!(
        (held.name(), held.count, held.damage().unwrap_or(0)),
        (expected, 1, damage),
        "{phase}: expected one {expected} with damage {damage}, got {held:?}"
    );
}

async fn interact(b: &Backend, c: &Client, id: i32) -> Vec<Event> {
    let mark = c.mark();
    poke(b, c, id).await;
    steps(b, 3).await;
    // Request authoritative slot state even when the interaction was rejected.
    super::edge_interact_support::refresh_hand(b, c).await;
    let ev = c.events_since(mark);
    assert!(
        c.st().entities.contains_key(&id),
        "target {id} must stay tracked after interaction:\n{}",
        fmt_events(&ev)
    );
    ev
}

fn rejected(ev: &[Event], subject: Subject, id: i32, phase: &str) {
    assert!(
        sounds_named(ev, subject.sound()).is_empty()
            && added(ev, vanilla::entity_type("item")).is_empty()
            && meta_reports(ev, id, 16).is_empty(),
        "{phase}: {} must emit no shear sound, item spawn or index-16 update:\n{}",
        subject.kind(),
        fmt_events(ev)
    );
}

fn assert_drops(ev: &[Event], subject: Subject) {
    // SnowGolem.shear uses getEyeHeight(), Bogged.spawnShearedMushrooms
    // uses getBbHeight(). EntityTypes.java:315,179 gives the float dimensions.
    // Entity.java:2430-2443 promotes that float before the addition.
    // ServerEntity.java:91 and ClientboundAddEntityPacket.write preserve
    // the three doubles. Use the first item stack before any later merge.
    let (rolls, offset) = match subject {
        Subject::Snow => (1, 1.7_f32),
        Subject::Bogged => (2, 1.99_f32),
    };
    let drops = added(ev, vanilla::entity_type("item"));
    assert_eq!(
        drops.len(),
        rolls,
        "{}: one spawn per loot roll:\n{}",
        subject.kind(),
        fmt_events(ev)
    );
    if rolls == 2 {
        assert_ne!(
            drops[0].1, drops[1].1,
            "bogged must spawn two distinct item entities"
        );
    }
    for (_, item, pos, _) in drops {
        assert_eq!(
            pos,
            [AT[0], AT[1] + f64::from(offset), AT[2]],
            "item {item} must spawn at the species-specific offset"
        );
        // ItemEntity.java:45 DATA_ITEM follows Entity's eight accessors.
        let Some(MetaValue::Stack(stack)) = paired_meta(ev, item, 8) else {
            panic!(
                "missing paired item stack for drop {item}:\n{}",
                fmt_events(ev)
            );
        };
        assert_eq!(stack.count, 1, "one item per roll, got {stack:?}");
        match subject {
            Subject::Snow => assert_eq!(stack.name(), "carved_pumpkin", "snow golem head drop"),
            Subject::Bogged => assert!(
                matches!(stack.name(), "brown_mushroom" | "red_mushroom"),
                "bogged must drop mushrooms, got {stack:?}"
            ),
        }
    }
}

/// VANILLA: world/entity/animal/golem/SnowGolem.java:49-51,73-87,151-196
/// and world/entity/monster/skeleton/Bogged.java:34-36,47-91,135-149.
/// PATH: server/network/ServerGamePacketListenerImpl.handleInteract:2126
/// → world/entity/player/Player.interactOn:800 → Mob.interact:1224 →
/// mobInteract. Only shears + ready succeed. Snow clears the pumpkin
/// (16 & -17 = 0), bogged sets sheared. Both use SoundSource.PLAYERS
/// (ordinal 7), null exclusion, unit volume/pitch and hurtAndBreak(1).
/// EXPECT: one actor SoundEntity on the target, one fresh index-16 row,
/// one carved pumpkin or two one-count mushroom rolls. Stick, second
/// shear and an already spent NBT subject produce none. Survival wears
/// the shears by one or breaks at 238. Creative leaves them pristine.
/// WHY: SynchedEntityData.defineId uses ClassTreeIdRegistry.define.
/// Entity.java:257-271 + LivingEntity.java:184-190 + Mob.java:103 give
/// 8+7+1 slots, neither intermediate hierarchy adds another. Pairing
/// omits defaults, dirty changes include them (ServerEntity.java:97,
/// 340-341,410-416). loot_table/shearing/{snow_golem,bogged}.json select
/// one or two rolls with replacement. LivingEntity.java:1727-1741
/// spawns each result separately. ItemStack.java:451-480,506-521,
/// Items.java:1555, GameType.java:68-79 and Player.java:1282 define wear.
/// DETECTS: swapped flag types or polarity, repeated loot, wrong drop
/// height, pooled mushroom stacks, actor exclusion, wrong wear and
/// loss of shearing effects on the final use.
/// LIMITS: the clock steps flush packets. No timing or RNG frequency
/// assertion. The last-use leg requires component-aware /item setup.
async fn scenario(b: &Backend, subject: Subject, tool: Tool) {
    let c = rig(b, OP, [8.5, 64.0, 8.5]).await;
    if tool == Tool::Creative {
        set_creative(b, &c).await;
        b.quiet().await;
    }
    let (_, id, _, _) = summon_wait_trim(b, &c, subject.kind(), AT, FIXTURE).await;
    steps(b, 3).await;
    assert_eq!(
        meta(&c, id, 16),
        None,
        "ready state is the omitted default on pairing"
    );

    if tool == Tool::Fresh {
        inventory(b, &c, OP, &[(0, "stick", 1)]).await;
        assert_hand(&c, "stick", 0, "wrong-tool setup");
        rejected(
            &interact(b, &c, id).await,
            subject,
            id,
            "stick on ready target",
        );
        assert_hand(&c, "stick", 0, "wrong-tool rejection");
    }

    let (spec, damage) = match tool {
        Tool::LastUse => ("shears[damage=237]", 237),
        Tool::Fresh | Tool::Creative => ("shears", 0),
    };
    inventory(b, &c, OP, &[(0, spec, 1)]).await;
    assert_hand(&c, "shears", damage, "before shear");
    let ev = interact(b, &c, id).await;
    let sounds = sounds_named(&ev, subject.sound());
    // Level.java:388 → ServerLevel.java:1131-1142 → PlayerList.java:670,
    // ClientboundSoundEntityPacket.write, SoundEvents.java:209,1557.
    assert!(
        matches!(sounds.as_slice(), [(_, Cb::SoundEntity {
            source: 7, id: target, volume: 1.0, pitch: 1.0, ..
        })] if *target == id),
        "expected one actor {} SoundEntity for {id} at PLAYERS 1/1, got {sounds:?}:\n{}",
        subject.sound(),
        fmt_events(&ev)
    );
    let flags: Vec<_> = meta_reports(&ev, id, 16)
        .into_iter()
        .map(|(_, value)| value)
        .collect();
    assert_eq!(
        flags,
        [subject.spent()],
        "one typed spent-state transition for {id}:\n{}",
        fmt_events(&ev)
    );
    assert_drops(&ev, subject);
    match tool {
        Tool::LastUse => assert!(
            slot(&c, 36).is_empty(),
            "damage 237 + 1 must break shears, got {:?}",
            slot(&c, 36)
        ),
        Tool::Creative => assert_hand(&c, "shears", 0, "creative shear"),
        Tool::Fresh => {
            assert_hand(&c, "shears", 1, "first shear");
            rejected(&interact(b, &c, id).await, subject, id, "repeat shear");
            assert_hand(&c, "shears", 1, "repeat shear");
            let (_, other, _, _) = summon_wait_trim(
                b,
                &c,
                subject.kind(),
                [10.5, 65.0, 8.5],
                subject.loaded_spent(),
            )
            .await;
            steps(b, 3).await;
            assert_ne!(other, id, "loaded control must be a different target");
            assert_eq!(
                meta(&c, other, 16),
                Some(subject.spent()),
                "spent NBT must pair with the same typed state"
            );
            rejected(
                &interact(b, &c, other).await,
                subject,
                other,
                "loaded spent state",
            );
            assert_hand(&c, "shears", 1, "loaded spent state");
        }
    }
    c.assert_healthy();
}

dual! {
    snow_golem_single_use / stock_snow_golem_single_use => scenario(Subject::Snow, Tool::Fresh);
    bogged_single_use / stock_bogged_single_use => scenario(Subject::Bogged, Tool::Fresh);
    snow_golem_last_durability / stock_snow_golem_last_durability => scenario(Subject::Snow, Tool::LastUse);
    bogged_last_durability / stock_bogged_last_durability => scenario(Subject::Bogged, Tool::LastUse);
    snow_golem_creative / stock_snow_golem_creative => scenario(Subject::Snow, Tool::Creative);
    bogged_creative / stock_bogged_creative => scenario(Subject::Bogged, Tool::Creative);
}
