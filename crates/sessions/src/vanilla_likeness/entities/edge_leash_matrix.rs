//! `Leashable::canBeLeashed()` allowed/blocked entity matrix in 26.3.
//!
//! VANILLA (`unz/`):
//! - Allowed:
//!   - `cow` (`Mob.java:1402-1404`: `!(this instanceof Enemy)`)
//!   - `oak_boat` (`AbstractBoat.java:58`: `implements Leashable` -> default `true`)
//!   - `hoglin` (`Hoglin.java:88-90`: `return true` — overridden despite `Enemy`!)
//!   - `zoglin` (`Zoglin.java:163-165`: `return true`)
//!   - `squid` (`Squid.java:90-92`: `return true`)
//!   - `dolphin` (`Dolphin.java:366-368`: `return true`)
//!   - `sulfur_cube` WITH body item (`SulfurCube.java:243-245`: `return this.hasBodyItem()`)
//! - Blocked:
//!   - `sulfur_cube` WITHOUT body item (`!hasBodyItem()`)
//!   - `zombie` (`Mob.java:1402-1404`: `instanceof Enemy`)
//!   - `villager` & `wandering_trader` (`AbstractVillager.java:218-220`: `false`)
//!   - `turtle` (`Turtle.java:289-291`: `false`)
//!   - `panda` (`Panda.java:326-328`: `false`)
//!   - `bat` (`AmbientCreature.java:14-16`: `false`)
//!   - `cod` (`WaterAnimal.java:72-74`: `false`)
//!   - `slime` (`Slime implements Enemy` -> `Mob.java:1403`: `false`)
//!   - `armor_stand` & `minecart` (`!Leashable`)
//!
//! EXPECT: all 7 `ALLOWED` targets emit `SetEntityLink(*, me)` and `item.lead.tied`
//!   with entity-appropriate `SoundSource` (`HOSTILE` 5 for `hoglin`/`zoglin`,
//!   `NEUTRAL` 6 otherwise); all 11 `BLOCKED` targets emit no `SetEntityLink` and
//!   keep slot 36 lead count at 1 under `refresh_hand`.
//!
//! DETECTS: wrong `canBeLeashed()` allow/deny overrides across boats, enemies,
//!   villagers, aquatic mobs, bats, or 26.3 `sulfur_cube`.

use super::edge_leash_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;

const ALLOWED: &[(&str, &str, i32)] = &[
    ("cow", "{NoAI:1b}", SRC_NEUTRAL),
    ("oak_boat", "{NoGravity:1b}", SRC_NEUTRAL),
    (
        "hoglin",
        "{NoAI:1b,IsImmuneToZombification:1b}",
        SRC_HOSTILE,
    ),
    ("zoglin", "{NoAI:1b}", SRC_HOSTILE),
    ("squid", "{NoAI:1b}", SRC_NEUTRAL),
    ("dolphin", "{NoAI:1b}", SRC_NEUTRAL),
    (
        "sulfur_cube",
        "{NoAI:1b,equipment:{body:{id:\"minecraft:stone\",count:1}}}",
        SRC_NEUTRAL,
    ),
];

const BLOCKED: &[(&str, &str)] = &[
    ("sulfur_cube", "{NoAI:1b}"),
    ("zombie", "{NoAI:1b,Invulnerable:1b}"),
    ("villager", "{NoAI:1b}"),
    ("wandering_trader", "{NoAI:1b,Offers:{Recipes:[]}}"),
    ("turtle", "{NoAI:1b}"),
    ("panda", "{NoAI:1b}"),
    ("bat", "{NoAI:1b,NoGravity:1b}"),
    ("cod", "{NoAI:1b}"),
    ("slime", "{NoAI:1b,Size:0}"),
    ("armor_stand", "{NoGravity:1b}"),
    ("minecart", "{NoGravity:1b}"),
];

async fn sc_leash_can_be_leashed_allowed_matrix(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 3.5]).await;
    b.time_set(18000).await;

    for &(kind, nbt, want_src) in ALLOWED {
        let (_, id, _, _) = summon_wait_trim(b, &a, kind, [3.5, 64.0, 4.5], nbt).await;
        inventory(b, &a, OP, &[(0, "lead", 1)]).await;
        let m = a.mark();
        poke(b, &a, id).await;
        let ev = await_link_for(
            b,
            &a,
            m,
            id,
            a.entity(),
            10,
            &format!("{kind} {nbt} must allow leashing"),
        )
        .await;
        assert_sound(
            &ev,
            "item.lead.tied",
            want_src,
            1.0,
            1.0,
            &format!("{kind} allow"),
        );
        kill_one(b, &a, &format!("@e[type=minecraft:{kind},limit=1]")).await;
        steps(b, 1).await;
    }
    a.assert_healthy();
}

async fn sc_leash_can_be_leashed_blocked_matrix(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 3.5]).await;
    b.time_set(18000).await;

    for &(kind, nbt) in BLOCKED {
        let (_, id, _, _) = summon_wait_trim(b, &a, kind, [3.5, 64.0, 4.5], nbt).await;
        inventory(b, &a, OP, &[(0, "lead", 1)]).await;
        let m = a.mark();
        poke(b, &a, id).await;
        assert_no_link_for(
            b,
            &a,
            m,
            id,
            3,
            &format!("{kind} {nbt} must reject leashing"),
        )
        .await;
        super::edge_interact_support::refresh_hand(b, &a).await;
        assert_eq!(
            slot(&a, 36).count,
            1,
            "{kind}: blocked leash must not consume lead"
        );
        kill_one(b, &a, &format!("@e[type=minecraft:{kind},limit=1]")).await;
        steps(b, 1).await;
    }
    a.assert_healthy();
}

dual! {
    leash_allowed_matrix / leash_allowed_matrix_stock => sc_leash_can_be_leashed_allowed_matrix();
    leash_blocked_matrix / leash_blocked_matrix_stock => sc_leash_can_be_leashed_blocked_matrix();
}
