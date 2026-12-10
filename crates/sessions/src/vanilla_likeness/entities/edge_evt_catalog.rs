//! Catalog anchors for the generated EntityEvent matrix (`edge_evt`).
//! Status: awaiting independent validation.
//!
//! These are plain (non-network) tests over `edge_evt_rows.rs`, which
//! `scripts/vanilla_likeness/edge_evt_derive.py` generates from `unz/`:
//! - `world/entity/EntityEvent.java` — the 64 code constants (the complete
//!   enumeration that answers SCOUT_INVENTORY §6 open question Q4: codes
//!   exist up to 72, with gaps at 29, 30, 33, 36, 37, 43, 44, 57);
//! - the re-scanned literal emission sites (80 of them) and the hand-verified
//!   indirect sites (switch/ternary/parameter).
//!
//! The anchors re-check the generation against a hand reading of the same
//! sources; a derive-script parsing error fails here, exactly like the
//! `edge_sync2_cadence::matrix_anchor_values_match_entitytypes_java` anchor.
use super::edge_evt_rows::{ENTITY_EVENT_CATALOG, EvtSpec};

fn spec(code: i8) -> &'static EvtSpec {
    ENTITY_EVENT_CATALOG
        .iter()
        .find(|s| s.code == code)
        .unwrap_or_else(|| panic!("catalog has no row for code {code}"))
}

/// VANILLA: `world/entity/EntityEvent.java` declares exactly 64
///   `public static final byte` constants, codes 1..=72 with gaps at 29, 30,
///   33, 36, 37, 43, 44 and 57; code 0 has no constant but IS broadcast
///   (`world/entity/projectile/arrow/Arrow.java:89`).
/// EXPECT: the generated matrix holds one row per code number 0..=72 (73
///   rows), every constant appears on its code's row, the eight gap numbers
///   are rows with no constant, and code 0 is a constant-less row.
/// DETECTS: a dropped/duplicated constant, a wrong code<->name mapping, or a
///   missing gap row in the derive script.
#[test]
fn catalog_covers_every_code_number() {
    assert_eq!(
        ENTITY_EVENT_CATALOG.len(),
        73,
        "codes 0..=72 inclusive: 73 rows"
    );
    for code in 0..=72i8 {
        let s = spec(code);
        assert_eq!(s.code, code);
    }
    // Codes are unique (the find above would panic on a duplicate only if the
    // first matched; check explicitly).
    let mut seen = std::collections::HashSet::new();
    for s in ENTITY_EVENT_CATALOG {
        assert!(
            seen.insert(s.code),
            "duplicate catalog row for code {}",
            s.code
        );
    }
    // The 64 constants: every row whose java_name is a real constant.
    let constants: Vec<_> = ENTITY_EVENT_CATALOG
        .iter()
        .filter(|s| s.constant.is_some())
        .collect();
    assert_eq!(constants.len(), 64, "EntityEvent.java defines 64 constants");
    // The gap numbers: exactly these eight have no constant and are not code 0.
    let gaps: Vec<i8> = ENTITY_EVENT_CATALOG
        .iter()
        .filter(|s| s.constant.is_none() && s.code != 0)
        .map(|s| s.code)
        .collect();
    assert_eq!(gaps, vec![29, 30, 33, 36, 37, 43, 44, 57]);
    assert!(
        spec(0).constant.is_none(),
        "code 0 has no EntityEvent constant"
    );
    assert_eq!(spec(0).java_name, "NON_CATALOG");
}

/// VANILLA: hand-read `world/entity/EntityEvent.java` (lines 10-72): the
///   complete constant list, in file order, JUMP = 1 ... BOAT_LAUNCH = 72.
///   This is the full enumeration requested by SCOUT_INVENTORY §6 Q4 (the
///   earlier scout read truncated at ARMORSTAND_WOBBLE = 32).
/// EXPECT: every constant name<->code pair below matches its catalog row.
/// DETECTS: any wrong constant value or name in the generated matrix.
#[test]
fn constants_match_hand_read_entityevent_java() {
    const HAND_READ: &[(i8, &str)] = &[
        (1, "JUMP"),
        (2, "KINETIC_HIT"),
        (3, "DEATH"),
        (4, "START_ATTACKING"),
        (5, "STOP_ATTACKING"),
        (6, "TAMING_FAILED"),
        (7, "TAMING_SUCCEEDED"),
        (8, "SHAKE_WETNESS"),
        (9, "USE_ITEM_COMPLETE"),
        (10, "EAT_GRASS"),
        (11, "OFFER_FLOWER"),
        (12, "LOVE_HEARTS"),
        (13, "VILLAGER_ANGRY"),
        (14, "VILLAGER_HAPPY"),
        (15, "WITCH_HAT_MAGIC"),
        (16, "ZOMBIE_CONVERTING"),
        (17, "FIREWORKS_EXPLODE"),
        (18, "IN_LOVE_HEARTS"),
        (19, "SQUID_ANIM_SYNCH"),
        (20, "SILVERFISH_MERGE_ANIM"),
        (21, "GUARDIAN_ATTACK_SOUND"),
        (22, "REDUCED_DEBUG_INFO"),
        (23, "FULL_DEBUG_INFO"),
        (24, "PERMISSION_LEVEL_ALL"),
        (25, "PERMISSION_LEVEL_MODERATORS"),
        (26, "PERMISSION_LEVEL_GAMEMASTERS"),
        (27, "PERMISSION_LEVEL_ADMINS"),
        (28, "PERMISSION_LEVEL_OWNERS"),
        (31, "FISHING_ROD_REEL_IN"),
        (32, "ARMORSTAND_WOBBLE"),
        (34, "STOP_OFFER_FLOWER"),
        (35, "PROTECTED_FROM_DEATH"),
        (38, "DOLPHIN_LOOKING_FOR_TREASURE"),
        (39, "RAVAGER_STUNNED"),
        (40, "TRUSTING_FAILED"),
        (41, "TRUSTING_SUCCEEDED"),
        (42, "VILLAGER_SWEAT"),
        (45, "FOX_EAT"),
        (46, "TELEPORT"),
        (47, "MAINHAND_BREAK"),
        (48, "OFFHAND_BREAK"),
        (49, "HEAD_BREAK"),
        (50, "CHEST_BREAK"),
        (51, "LEGS_BREAK"),
        (52, "FEET_BREAK"),
        (53, "HONEY_SLIDE"),
        (54, "HONEY_JUMP"),
        (55, "SWAP_HANDS"),
        (56, "CANCEL_SHAKE_WETNESS"),
        (58, "START_RAM"),
        (59, "END_RAM"),
        (60, "POOF"),
        (61, "TENDRILS_SHIVER"),
        (62, "SONIC_CHARGE"),
        (63, "SNIFFER_DIGGING_SOUND"),
        (64, "ARMADILLO_PEEK"),
        (65, "BODY_BREAK"),
        (66, "SHAKE"),
        (67, "DROWN_PARTICLES"),
        (68, "SADDLE_BREAK"),
        (69, "RAVAGER_ROARED"),
        (70, "TNT_PRIME"),
        (71, "BOAT_SINK"),
        (72, "BOAT_LAUNCH"),
    ];
    assert_eq!(
        HAND_READ.len(),
        64,
        "the hand reading lists all 64 constants"
    );
    for &(code, name) in HAND_READ {
        let s = spec(code);
        assert_eq!(
            s.constant,
            Some(name),
            "code {code}: EntityEvent.java constant name mismatch"
        );
    }
}

/// VANILLA: `world/entity/EntityEvent.java:14` defines STOP_ATTACKING = 5,
///   but NO 26.3 source broadcasts code 5 (the broadcast scan finds zero
///   sites); code 0 is broadcast exactly once, at
///   `world/entity/projectile/arrow/Arrow.java:89` (an in-ground arrow with
///   non-empty pickup POTION_CONTENTS for >= 600 ticks), and has no constant.
///   Code 68 (SADDLE_BREAK) has the switch site at
///   `world/entity/LivingEntity.java:4203` but no `hurtAndBreak` caller ever
///   passes EquipmentSlot.SADDLE in 26.3 (grep-verified at derive time).
/// EXPECT: code 5's only trigger is its declaration; code 0's only trigger is
///   the Arrow literal; code 68's trigger set is the equipment-break switch.
/// DETECTS: a fabricated emission site, or treating dead codes as live.
#[test]
fn dead_code_5_noncatalog_0_and_saddle_68() {
    let five = spec(5);
    assert_eq!(five.constant, Some("STOP_ATTACKING"));
    assert_eq!(
        five.triggers.len(),
        1,
        "code 5 must have exactly the declaration-only site"
    );
    assert!(!five.triggers[0].literal);
    assert!(
        five.triggers[0]
            .site
            .ends_with("world/entity/EntityEvent.java"),
        "code 5 site: {}",
        five.triggers[0].site
    );
    assert!(five.triggers[0].summary.contains("no emission site"));

    let zero = spec(0);
    assert_eq!(zero.constant, None);
    let lits: Vec<_> = zero.triggers.iter().filter(|t| t.literal).collect();
    assert_eq!(lits.len(), 1, "code 0 has exactly one literal site");
    assert!(
        lits[0]
            .site
            .ends_with("world/entity/projectile/arrow/Arrow.java")
    );
    assert_eq!(lits[0].line, 89);

    let saddle = spec(68);
    assert_eq!(saddle.constant, Some("SADDLE_BREAK"));
    assert!(
        saddle
            .triggers
            .iter()
            .any(|t| t.site.ends_with("world/entity/LivingEntity.java") && t.line == 4203),
        "code 68 site: {:?}",
        saddle.triggers
    );
}

/// VANILLA: the literal-site enumeration hand-counted while reading the 26.3
///   sources (see `edge_evt_derive.py` TRIGGERS): code 3 has 4 literal sites
///   (LivingEntity.die, ServerPlayer.die, ThrownEgg.onHit, Snowball.onHit),
///   code 4 has 7 (EvokerFangs, IronGolem, Zoglin, Creaking, Ravager, Hoglin,
///   Warden doHurtTarget/spike), codes 6/7 have 5 each (horse/nautilus/wolf/
///   parrot/cat), code 12 has 3 (VillagerMakeLove x3), code 18 has 6
///   (VillagerMakeLove x2, Animal x2, Fox, Allay), code 59 has 3, code 60 has
///   2, and so on; codes 22/23, 24..28 and 47..52/65/68 have NO literal site
///   (they go through the ternary/switch handoffs). Total: 80 literal sites.
/// EXPECT: the per-code literal counts below match the matrix exactly.
/// DETECTS: a missed or duplicated emission site in the derive scan.
#[test]
fn literal_trigger_counts_match_hand_enumeration() {
    const LITERAL_COUNTS: &[(i8, usize)] = &[
        (0, 1),
        (1, 1),
        (2, 1),
        (3, 4),
        (4, 7),
        (6, 5),
        (7, 5),
        (8, 1),
        (9, 1),
        (10, 1),
        (11, 1),
        (12, 3),
        (13, 3),
        (14, 2),
        (15, 1),
        (16, 1),
        (17, 1),
        (18, 6),
        (19, 1),
        (20, 1),
        (21, 1),
        (31, 1),
        (32, 1),
        (34, 1),
        (35, 1),
        (38, 2),
        (39, 1),
        (40, 1),
        (41, 1),
        (42, 1),
        (45, 1),
        (46, 1),
        (53, 1),
        (54, 1),
        (55, 1),
        (56, 1),
        (58, 1),
        (59, 3),
        (60, 2),
        (61, 1),
        (62, 1),
        (63, 1),
        (64, 1),
        (66, 1),
        (67, 1),
        (69, 1),
        (70, 1),
        (71, 1),
        (72, 1),
    ];
    let mut total = 0usize;
    for &(code, want) in LITERAL_COUNTS {
        let got = spec(code).triggers.iter().filter(|t| t.literal).count();
        assert_eq!(got, want, "code {code}: literal site count");
        total += want;
    }
    // Codes with no literal site at all (dead/indirect/unused).
    for code in [
        5i8, 22, 23, 24, 25, 26, 27, 28, 47, 48, 49, 50, 51, 52, 65, 68,
    ] {
        let got = spec(code).triggers.iter().filter(|t| t.literal).count();
        assert_eq!(got, 0, "code {code} must have no literal site");
    }
    for code in [29i8, 30, 33, 36, 37, 43, 44, 57] {
        assert_eq!(
            spec(code).triggers.len(),
            0,
            "unused code {code} has no triggers"
        );
    }
    assert_eq!(
        total, 80,
        "the 26.3 sources contain 80 literal emission sites"
    );
    let scanned: usize = ENTITY_EVENT_CATALOG
        .iter()
        .map(|s| s.triggers.iter().filter(|t| t.literal).count())
        .sum();
    assert_eq!(scanned, 80, "matrix-wide literal site total");
}

/// VANILLA: the indirect emission handoffs, hand-verified at derive time:
///   `server/MinecraftServer.java:2385` (`value ? 22 : 23` for
///   REDUCED_DEBUG_INFO, sent to every player), `server/players/PlayerList.java:642`
///   (permission-level switch 24..28), `world/entity/LivingEntity.java:4203`
///   (`entityEventForEquipmentBreak` switch: MAINHAND 47, OFFHAND 48, HEAD 49,
///   CHEST 50, LEGS 51, FEET 52, BODY 65, SADDLE 68 — note the switch lists
///   FEET before LEGS), `world/entity/vehicle/minecart/MinecartSpawner.java:27`
///   (BaseSpawner.java:315 routes id=1 to the minecart), and
///   `world/entity/ai/behavior/AcquirePoi.java:95` (callers pass 14:
///   VillagerGoalPackages.java:40,42).
/// EXPECT: each code's indirect trigger points at its handoff site.
/// DETECTS: a wrong handoff attribution or a missing indirect site.
#[test]
fn indirect_trigger_sites_match_handoff_sources() {
    let at = |code: i8, suffix: &str, line: u32| {
        let s = spec(code);
        assert!(
            s.triggers
                .iter()
                .any(|t| !t.literal && t.site.ends_with(suffix) && t.line == line),
            "code {code}: no indirect site {suffix}:{line} in {:?}",
            s.triggers
        );
    };
    at(22, "server/MinecraftServer.java", 2385);
    at(23, "server/MinecraftServer.java", 2385);
    for code in 24..=28i8 {
        at(code, "server/players/PlayerList.java", 642);
    }
    for code in [47i8, 48, 49, 50, 51, 52, 65, 68] {
        at(code, "world/entity/LivingEntity.java", 4203);
    }
    at(1, "world/entity/vehicle/minecart/MinecartSpawner.java", 27);
    at(14, "world/entity/ai/behavior/AcquirePoi.java", 95);
}

/// VANILLA: every cited trigger site is a real file:line in `unz/`.
/// EXPECT: each site file exists and has at least `line` lines (a read-only
///   drift guard; the derive script re-scans the literals, this guards the
///   hand-written indirect lines against file renames/moves).
/// DETECTS: a stale citation after an `unz/` refresh.
#[test]
fn all_trigger_sites_exist_in_unz() {
    let mut checked = 0usize;
    for s in ENTITY_EVENT_CATALOG {
        for t in s.triggers {
            // CARGO_MANIFEST_DIR = <copy root>/crates/sessions, so `unz/`
            // sits two levels up (a symlink to the read-only reference tree).
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../unz")
                .join(t.site);
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("trigger site {} does not exist: {e}", t.site));
            let lines = text.lines().count();
            assert!(
                (t.line as usize) <= lines,
                "{}:{} is out of range (file has {lines} lines)",
                t.site,
                t.line
            );
            checked += 1;
        }
    }
    assert!(
        checked >= 95,
        "expected at least 95 cited sites, checked {checked}"
    );
}
