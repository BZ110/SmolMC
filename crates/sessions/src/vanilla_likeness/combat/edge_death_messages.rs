//! Death message for every damage type in `unz/data/minecraft/damage_type`,
//! in four attribution variants. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/level/ServerPlayer.java` `die`: SHOW_DEATH_MESSAGES (default
//!   true) → `ClientboundPlayerCombatKillPacket(id, getCombatTracker()
//!   .getDeathMessage())` to the victim and `broadcastSystemMessage(msg,
//!   false)` to every player (no team).
//! - `world/damagesource/CombatTracker.java` `getDeathMessage`: the last
//!   entry's source decides. `deathMessageType` FALL_VARIANTS with a most
//!   significant fall → fall message; INTENTIONAL_GAME_DESIGN →
//!   `translatable("death.attack." + msgId + ".message", victim,
//!   wrapInSquareBrackets(translatable(msgId + ".link")))`; otherwise
//!   `DamageSource.getLocalizedDeathMessage`.
//! - `world/damagesource/DamageSource.java` `getLocalizedDeathMessage`:
//!   no causing and no direct entity → `death.attack.<msgId>.player`
//!   (victim, kill credit) if `victim.getKillCredit()` is non-null, else
//!   `death.attack.<msgId>` (victim). With an entity →
//!   `death.attack.<msgId>.item` (victim, entity, `held.getDisplayName()`)
//!   when the causing living entity's main hand has `custom_name`, else
//!   `death.attack.<msgId>` (victim, entity).
//! - `server/commands/DamageCommand.java`: `damage <t> <n> <type>` →
//!   `new DamageSource(type)`; `by <e>` → causing = direct = e.
//! - `world/entity/LivingEntity.java` `resolvePlayerResponsibleForDamage`
//!   (`setLastHurtByPlayer(player, 100)`), `getKillCredit`.
//! - Table: `data/minecraft/damage_type/*.json` `message_id` and
//!   `death_message_type` (all 51 entries, copied verbatim below).
//!
//! The four variants:
//! - `plain`: `/damage V 1000 <type>`.
//! - `by_player`: `/damage V 1000 <type> by A` (A holds nothing).
//! - `by_named_item`: as `by_player`, A holds a diamond sword named "Blade".
//! - `credited`: `/damage V 1 generic by A`, 25 ticks, then the sourceless
//!   `/damage V 1000 <type>` (kill credit A, memory 100 ticks).
//!
//! FALL_VARIANTS (`fall`, `ender_pearl`) reach `getLocalizedDeathMessage`
//! here because `getMostSignificantFall` is null: every entry has fall
//! distance 0 (the victim stands on the ground) and no fall location (no
//! climbable, not in water), so neither the `bestFall > 5` nor the
//! `altDamage > 5` branch applies.
//!
//! On SmolMC every case needs `/damage` (gamemaster): the operator gate
//! panics with MISSING FUNCTIONALITY until SmolMC can grant operator status.
//! The full vanilla assertion follows, so each case becomes meaningful then.
//! Stock witnesses run all 51 rows of a variant on one stock server,
//! respawning the victim between rows, and report every failing row.

use super::edge_death_common::*;

use super::pvp_support::equip;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Dmt {
    Default,
    FallVariants,
    Intentional,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Variant {
    Plain,
    ByPlayer,
    ByNamedItem,
    Credited,
}

#[derive(Clone, Copy, Debug)]
struct Row {
    id: &'static str,
    msg: &'static str,
    dmt: Dmt,
}

const BLADE: &str = "diamond_sword[custom_name=\"Blade\"]";

/// `data/minecraft/damage_type/<id>.json`: (file name, `message_id`,
/// `death_message_type`). Calls `$cb!($($pre)* ; rows...)`.
macro_rules! damage_table {
    ($cb:ident ! ($($pre:tt)*)) => {
        $cb!($($pre)* ;
            (arrow, "arrow", "arrow", Default),
            (bad_respawn_point, "bad_respawn_point", "badRespawnPoint", Intentional),
            (cactus, "cactus", "cactus", Default),
            (campfire, "campfire", "inFire", Default),
            (cramming, "cramming", "cramming", Default),
            (dragon_breath, "dragon_breath", "dragonBreath", Default),
            (drown, "drown", "drown", Default),
            (dry_out, "dry_out", "dryout", Default),
            (ender_pearl, "ender_pearl", "fall", FallVariants),
            (explosion, "explosion", "explosion", Default),
            (fall, "fall", "fall", FallVariants),
            (falling_anvil, "falling_anvil", "anvil", Default),
            (falling_block, "falling_block", "fallingBlock", Default),
            (falling_stalactite, "falling_stalactite", "fallingStalactite", Default),
            (fireball, "fireball", "fireball", Default),
            (fireworks, "fireworks", "fireworks", Default),
            (fly_into_wall, "fly_into_wall", "flyIntoWall", Default),
            (freeze, "freeze", "freeze", Default),
            (generic, "generic", "generic", Default),
            (generic_kill, "generic_kill", "genericKill", Default),
            (hot_floor, "hot_floor", "hotFloor", Default),
            (in_fire, "in_fire", "inFire", Default),
            (in_wall, "in_wall", "inWall", Default),
            (indirect_magic, "indirect_magic", "indirectMagic", Default),
            (lava, "lava", "lava", Default),
            (lightning_bolt, "lightning_bolt", "lightningBolt", Default),
            (mace_smash, "mace_smash", "mace_smash", Default),
            (magic, "magic", "magic", Default),
            (mob_attack, "mob_attack", "mob", Default),
            (mob_attack_no_aggro, "mob_attack_no_aggro", "mob", Default),
            (mob_projectile, "mob_projectile", "mob", Default),
            (on_fire, "on_fire", "onFire", Default),
            (out_of_world, "out_of_world", "outOfWorld", Default),
            (outside_border, "outside_border", "outsideBorder", Default),
            (player_attack, "player_attack", "player", Default),
            (player_explosion, "player_explosion", "explosion.player", Default),
            (sonic_boom, "sonic_boom", "sonic_boom", Default),
            (spear, "spear", "spear", Default),
            (spit, "spit", "mob", Default),
            (stalagmite, "stalagmite", "stalagmite", Default),
            (starve, "starve", "starve", Default),
            (sting, "sting", "sting", Default),
            (sulfur_cube_hot, "sulfur_cube_hot", "sulfurCubeHot", Default),
            (sweet_berry_bush, "sweet_berry_bush", "sweetBerryBush", Default),
            (thorns, "thorns", "thorns", Default),
            (thrown, "thrown", "thrown", Default),
            (trident, "trident", "trident", Default),
            (unattributed_fireball, "unattributed_fireball", "onFire", Default),
            (wind_charge, "wind_charge", "mob", Default),
            (wither, "wither", "wither", Default),
            (wither_skull, "wither_skull", "witherSkull", Default),
        );
    };
}

macro_rules! table_const {
    (; $(($name:ident, $id:literal, $msg:literal, $dmt:ident)),* $(,)?) => {
        const TABLE: &[Row] = &[$(Row { id: $id, msg: $msg, dmt: Dmt::$dmt }),*];
    };
}
damage_table!(table_const!());

/// (translation key, plain text) vanilla sends for `row` in `variant`.
fn expected(row: Row, variant: Variant) -> (String, String) {
    let (v, a) = (DEFENDER, ATTACKER);
    let m = row.msg;
    if row.dmt == Dmt::Intentional {
        let key = format!("death.attack.{m}.message");
        let plain = format!("{key}[{v},chat.square_brackets[death.attack.{m}.link]]");
        return (key, plain);
    }
    match variant {
        Variant::Plain => (
            format!("death.attack.{m}"),
            format!("death.attack.{m}[{v}]"),
        ),
        Variant::ByPlayer => (
            format!("death.attack.{m}"),
            format!("death.attack.{m}[{v},{a}]"),
        ),
        Variant::ByNamedItem => (
            format!("death.attack.{m}.item"),
            format!("death.attack.{m}.item[{v},{a},chat.square_brackets[Blade]]"),
        ),
        Variant::Credited => (
            format!("death.attack.{m}.player"),
            format!("death.attack.{m}.player[{v},{a}]"),
        ),
    }
}

/// Kills the living defender with `row`'s damage type in `variant` and
/// compares the victim's CombatKill message and both players' death chat
/// with vanilla. Returns a description of every mismatch.
async fn row_outcome(
    b: &Backend,
    a: &Client,
    d: &Client,
    row: Row,
    variant: Variant,
) -> Result<(), String> {
    let (am, dm) = (a.mark(), d.mark());
    match variant {
        Variant::Plain => damage(b, a, DEFENDER, 1000.0, row.id, None).await,
        Variant::ByPlayer | Variant::ByNamedItem => {
            damage(b, a, DEFENDER, 1000.0, row.id, Some(ATTACKER)).await
        }
        Variant::Credited => {
            damage(b, a, DEFENDER, 1.0, "generic", Some(ATTACKER)).await;
            b.tick_bulk(25).await;
            damage(b, a, DEFENDER, 1000.0, row.id, None).await;
        }
    }
    b.tick_bulk(2).await;
    let (key, plain) = expected(row, variant);
    let victim = d.events_since(dm);
    let killer = a.events_since(am);
    let got_kill = kill_messages(&victim);
    let got_chat_v = death_chat(&victim);
    let got_chat_a = death_chat(&killer);
    let want_kill = vec![(Some(key.clone()), plain.clone())];
    let want_chat = vec![plain.clone()];
    let hp = health(d);
    if hp == 0.0 && got_kill == want_kill && got_chat_v == want_chat && got_chat_a == want_chat {
        Ok(())
    } else {
        Err(format!(
            "{} ({variant:?}): vanilla health 0 and message {plain}; got health {hp}, CombatKill {got_kill:?}, victim chat {got_chat_v:?}, killer chat {got_chat_a:?}",
            row.id
        ))
    }
}

async fn setup(b: &Backend, variant: Variant) -> (Client, Client) {
    let (a, d) = duelists(b, &[], &[]).await;
    if variant == Variant::ByNamedItem {
        equip(b, &a, ATTACKER, &[(HOTBAR0, BLADE, 1)]).await;
    }
    (a, d)
}

/// One SmolMC case (one damage type, one variant).
async fn smol_case(variant: Variant, row: Row) {
    let b = Backend::smolmc(Spec::survival()).await;
    let (a, d) = setup(&b, variant).await;
    if let Err(e) = row_outcome(&b, &a, &d, row, variant).await {
        panic!("{e}\nvictim events:\n{}", tail(&d, 25));
    }
    a.assert_healthy();
    d.assert_healthy();
}

/// Stock witness: all 51 rows of `variant` on one server.
async fn stock_variant(variant: Variant) {
    let b = Backend::stock("smolmc-flat").await;
    let (a, d) = setup(&b, variant).await;
    let mut failures = Vec::new();
    for &row in TABLE {
        if let Err(e) = row_outcome(&b, &a, &d, row, variant).await {
            failures.push(e);
        }
        if health(&d) <= 0.0 {
            respawn(&b, &d).await;
        }
        assert_health(&d, 20.0, "PRECONDITION respawned victim");
    }
    assert!(
        failures.is_empty(),
        "{} of {} rows differ from the vanilla expectation:\n{}",
        failures.len(),
        TABLE.len(),
        failures.join("\n")
    );
    a.assert_healthy();
    d.assert_healthy();
}

macro_rules! smol_tests {
    ($variant:expr ; $(($name:ident, $id:literal, $msg:literal, $dmt:ident)),* $(,)?) => {$(
        /// VANILLA/EXPECT/DETECTS: see the module documentation; this case
        /// is the row named by the test for the variant named by its module.
        #[tokio::test(start_paused = true)]
        async fn $name() {
            super::smol_case($variant, super::Row { id: $id, msg: $msg, dmt: super::Dmt::$dmt }).await;
        }
    )*};
}

/// VANILLA: `getLocalizedDeathMessage`, no entity, no kill credit:
///   `death.attack.<msgId>[victim]`; badRespawnPoint uses `.message` + link.
/// EXPECT: CombatKill and both players' chat carry exactly that text.
/// DETECTS: a generic message for every cause, wrong msgId mapping (e.g.
///   campfire → inFire, ender_pearl → fall, spit/wind_charge → mob),
///   inventing a killer, missing intentional-game-design link.
mod plain {
    use super::Variant;
    damage_table!(smol_tests!(Variant::Plain));
}
/// VANILLA: causing entity A (no named item): `death.attack.<msgId>[victim, A]`.
/// EXPECT/DETECTS: as `plain`, plus dropping or misplacing the killer name.
mod by_player {
    use super::Variant;
    damage_table!(smol_tests!(Variant::ByPlayer));
}
/// VANILLA: A's main hand has `custom_name` "Blade":
///   `death.attack.<msgId>.item[victim, A, chat.square_brackets[Blade]]`.
/// EXPECT/DETECTS: missing `.item` variant for non-melee types, wrong
///   display-name wrapping. Intentional game design ignores the item.
mod by_named_item {
    use super::Variant;
    damage_table!(smol_tests!(Variant::ByNamedItem));
}
/// VANILLA: sourceless damage while A holds kill credit (hit 25 ticks
///   earlier, memory 100): `death.attack.<msgId>.player[victim, A]`.
/// EXPECT/DETECTS: ignoring kill credit for environmental deaths.
mod credited {
    use super::Variant;
    damage_table!(smol_tests!(Variant::Credited));
}

#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_all_types_plain() {
    stock_variant(Variant::Plain).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_all_types_by_player() {
    stock_variant(Variant::ByPlayer).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_all_types_by_named_item() {
    stock_variant(Variant::ByNamedItem).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_all_types_credited() {
    stock_variant(Variant::Credited).await;
}
