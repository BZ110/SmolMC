//! Death loot of a player: inventory sections, drop origin and motion,
//! experience orbs, curse of vanishing, keep_inventory and mob_drops.
//! Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/level/ServerPlayer.java` `die`: `if (!isSpectator())
//!   dropAllDeathLoot(level, source)`.
//! - `world/entity/LivingEntity.java` `dropAllDeathLoot`: loot table only if
//!   `shouldDropLoot` (MOB_DROPS); `dropEquipment` and `dropExperience`
//!   unconditionally. `dropExperience`: `isAlwaysExperienceDropper()` (true
//!   for players) → `ExperienceOrb.award(level, position(),
//!   getExperienceReward(level, killer))`. `createItemStackToDrop(stack,
//!   randomly=true, ...)`: `new ItemEntity(x, getEyeY() - 0.30000001192092896,
//!   z)`, pickup delay 40, motion `(-sin(dir) * pow, 0.20000000298023224,
//!   cos(dir) * pow)` with `pow = nextFloat() * 0.5F`.
//! - `world/entity/player/Player.java` `dropEquipment`: unless KEEP_INVENTORY,
//!   `destroyVanishingCursedItems()` (removes stacks with
//!   PREVENT_EQUIPMENT_DROP, i.e. curse of vanishing) then
//!   `inventory.dropAll()` (`Inventory.dropAll`: every non-empty slot of
//!   the 36 main slots, then `equipment.dropAll` for armour and offhand).
//!   `getBaseExperienceReward`: `!KEEP_INVENTORY && !isSpectator() ?
//!   min(experienceLevel * 7, 100) : 0`; `isAlwaysExperienceDropper` true.
//! - `world/entity/ExperienceOrb.java` `awardWithDirection`: split by
//!   `getExperienceValue` (2477, 1237, 617, 307, 149, 73, 37, 17, 7, 3, 1
//!   thresholds); `tryMergeToExisting` only merges orbs of EQUAL value.
//!   `DATA_VALUE` is entity data index 8 (Entity defines 0-7).
//! - `world/entity/Avatar.java` standing eye height 1.62F;
//!   `ServerPlayer.die` does not change the pose (only `LivingEntity.die`,
//!   which it overrides without calling, sets DYING).
//! - `world/level/gamerules/GameRules.java`: KEEP_INVENTORY false,
//!   MOB_DROPS true by default.

use super::edge_death_common::*;
use super::pvp_layers::hit;
use super::pvp_support::equip;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// A (diamond sword) and D (empty inventory).
async fn setup(b: &Backend) -> (Client, Client) {
    duelists(b, &[(HOTBAR0, "diamond_sword", 1)], &[]).await
}
/// Weakens D to 1 HP while unarmoured (so stock's generic weakening damage
/// is not reduced by armour), then gives D exactly `d_items`.
async fn arm(b: &Backend, a: &Client, d: &Client, d_items: &[(usize, &str, i32)]) {
    weaken(b, a, d, DEFENDER, 1.0).await;
    if !d_items.is_empty() {
        equip(b, d, DEFENDER, d_items).await;
    }
}
/// A's fully charged diamond sword (7, or 6.3 through an iron chestplate)
/// kills D at 1 HP; 3 ticks pass.
async fn kill_d(b: &Backend, a: &Client, d: &Client) {
    hit(b, a, d).await;
    assert_health(d, 0.0, "PRECONDITION lethal sword hit");
    b.tick_bulk(3).await;
}

/// Item entities added in `ev` as ("<count>x<item>", pos, vel), the stack
/// read from the observer's entity view (`ItemEntity.DATA_ITEM`, index 8).
fn dropped(obs: &Client, ev: &[Event]) -> Vec<(String, [f64; 3], [f64; 3])> {
    let item = vanilla::entity_type("item");
    let added: Vec<(i32, [f64; 3], [f64; 3])> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity {
                id, kind, pos, vel, ..
            } if kind == item => Some((id, pos, vel)),
            _ => None,
        })
        .collect();
    let st = obs.st();
    added
        .into_iter()
        .map(|(id, pos, vel)| {
            let stack = st.entities.get(&id).and_then(|e| match e.meta.get(&8) {
                // Count and item only: the killing blow also wears the
                // chestplate (`hurtArmor`), adding a damage component.
                Some(MetaValue::Stack(s)) => Some(format!("{}x{}", s.count, s.name())),
                _ => None,
            });
            (stack.unwrap_or_else(|| "<no item data>".into()), pos, vel)
        })
        .collect()
}

/// Experience orb values added in `ev` (`ExperienceOrb.DATA_VALUE`, index
/// 8), read from the entity data that accompanies each AddEntity (orbs
/// home in on nearby players and may be collected before the test reads
/// the observer's entity view).
fn orbs(ev: &[Event]) -> Vec<i32> {
    let orb = vanilla::entity_type("experience_orb");
    let ids: Vec<i32> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == orb => Some(id),
            _ => None,
        })
        .collect();
    let mut v: Vec<i32> = ids
        .into_iter()
        .map(|id| {
            ev.iter()
                .find_map(|e| match &e.pkt {
                    Cb::EntityData { id: i, values } if *i == id => {
                        values.iter().find_map(|(k, val)| match (k, val) {
                            (8, MetaValue::Int(x)) => Some(*x),
                            _ => None,
                        })
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("experience orb {id}: no DATA_VALUE in its entity data"))
        })
        .collect();
    v.sort_unstable();
    v
}

/// VANILLA: `Inventory.dropAll` drops every non-empty main slot and every
///   equipment slot (armour, offhand), one ItemEntity per stack.
/// EXPECT: A sees exactly four item entities: 3 dirt (hotbar), 5
///   cobblestone (main inventory), 1 iron_chestplate (chest), 7 arrow
///   (offhand).
/// DETECTS: armour or offhand kept, main inventory not dropped, stacks
///   split or merged on drop, keep-inventory policy.
async fn drops_every_section(b: &Backend) {
    let items = [
        (HOTBAR0, "dirt", 3),
        (9, "cobblestone", 5),
        (CHEST, "iron_chestplate", 1),
        (OFFHAND, "arrow", 7),
    ];
    let (a, d) = setup(b).await;
    arm(b, &a, &d, &items).await;
    let am = a.mark();
    kill_d(b, &a, &d).await;
    let mut got: Vec<String> = dropped(&a, &a.events_since(am))
        .into_iter()
        .map(|(s, _, _)| s)
        .collect();
    got.sort();
    assert_eq!(
        got,
        vec!["1xiron_chestplate", "3xdirt", "5xcobblestone", "7xarrow"],
        "item entities seen by A:\n{}",
        quiet(&a.events_since(am))
    );
    a.assert_healthy();
}

/// VANILLA: a death drop spawns at (x, eyeY - 0.30000001192092896, z) of
///   the standing victim: (2.5, 64 + (double) 1.62F - 0.30000001192092896,
///   0.5), with vertical motion 0.20000000298023224 and horizontal speed
///   `pow` < 0.5.
/// EXPECT: AddEntity position exactly that; velocity y within 1/32766 of
///   0.2 and horizontal length below 0.5 + 1/32766.
/// WHY: AddEntity carries the position as doubles; the velocity is an
///   `LpVec3` (15-bit components scaled by ceil(max |component|) = 1 here,
///   so the quantisation error is at most 1/32766 per component).
/// DETECTS: drops at the feet, at the death point of the camera, with
///   no upward toss or with thrown-from-hand motion.
async fn drop_origin_and_motion(b: &Backend) {
    let (a, d) = setup(b).await;
    arm(b, &a, &d, &[(HOTBAR0, "dirt", 3)]).await;
    let am = a.mark();
    kill_d(b, &a, &d).await;
    let got = dropped(&a, &a.events_since(am));
    assert_eq!(got.len(), 1, "one dropped stack: {got:?}");
    let (_, pos, vel) = &got[0];
    let y = 64.0 + f64::from(1.62f32) - 0.30000001192092896;
    assert_eq!(*pos, [B_POS[0], y, B_POS[2]], "drop origin");
    let q = 1.0 / 32766.0;
    assert!(
        (vel[1] - 0.20000000298023224).abs() <= q,
        "vertical toss {vel:?}"
    );
    assert!(
        (vel[0] * vel[0] + vel[2] * vel[2]).sqrt() < 0.5 + q,
        "horizontal speed {vel:?}"
    );
    a.assert_healthy();
}

/// VANILLA: a victim with nothing in its inventory drops no item entity.
/// EXPECT: no item AddEntity at A within 3 ticks of the death.
/// DETECTS: phantom drops (air stacks, starter kits).
async fn empty_inventory_no_drops(b: &Backend) {
    let (a, d) = setup(b).await;
    arm(b, &a, &d, &[]).await;
    let am = a.mark();
    kill_d(b, &a, &d).await;
    assert_eq!(
        dropped(&a, &a.events_since(am)),
        vec![],
        "item entities seen by A"
    );
    a.assert_healthy();
}

/// Sets D's level with `/experience set PvpDefender <level> levels`
/// (`ExperienceCommand`, gamemaster).
async fn set_level(b: &Backend, a: &Client, level: i32) {
    admin(
        b,
        a,
        &format!("experience set {DEFENDER} {level} levels"),
        "experience levels on",
        "commands.experience.set.levels.success.single[",
    )
    .await;
    b.tick_bulk(2).await;
}

/// VANILLA: reward `min(level * 7, 100)` split by `getExperienceValue`;
///   values within one award are distinct here, so nothing merges.
///   Level 0 → none; 1 → [7]; 3 → 21 = [17, 3, 1]; 14 → 98 = [73, 17, 7,
///   1]; 15 → 105 capped to 100 = [73, 17, 7, 3]; 30 → 100 = [73, 17, 7, 3].
/// EXPECT: exactly those orb values (sorted) seen by A.
/// DETECTS: no XP drop, the full total dropped, wrong cap or multiplier,
///   one big orb instead of vanilla's split.
async fn xp_orbs(b: &Backend, level: i32, want: &[i32]) {
    let (a, d) = setup(b).await;
    arm(b, &a, &d, &[]).await;
    set_level(b, &a, level).await;
    let am = a.mark();
    kill_d(b, &a, &d).await;
    let mut want = want.to_vec();
    want.sort_unstable();
    assert_eq!(
        orbs(&a.events_since(am)),
        want,
        "orb values for level {level}"
    );
    a.assert_healthy();
}
async fn xp_level_0(b: &Backend) {
    xp_orbs(b, 0, &[]).await;
}
async fn xp_level_1(b: &Backend) {
    xp_orbs(b, 1, &[7]).await;
}
async fn xp_level_3(b: &Backend) {
    xp_orbs(b, 3, &[17, 3, 1]).await;
}
async fn xp_level_14(b: &Backend) {
    xp_orbs(b, 14, &[73, 17, 7, 1]).await;
}
async fn xp_level_15(b: &Backend) {
    xp_orbs(b, 15, &[73, 17, 7, 3]).await;
}
async fn xp_level_30(b: &Backend) {
    xp_orbs(b, 30, &[73, 17, 7, 3]).await;
}

/// VANILLA: MOB_DROPS false gates only the loot table (`shouldDropLoot`);
///   player equipment and experience (`isAlwaysExperienceDropper`) still
///   drop.
/// EXPECT: with `mob_drops false`, level 1 and 3 dirt: one 7-orb and the
///   dirt item.
/// DETECTS: applying mob_drops to players.
async fn mob_drops_false_player_still_drops(b: &Backend) {
    let (a, d) = setup(b).await;
    arm(b, &a, &d, &[(HOTBAR0, "dirt", 3)]).await;
    gamerule(b, &a, "mob_drops", "false").await;
    set_level(b, &a, 1).await;
    let am = a.mark();
    kill_d(b, &a, &d).await;
    let ev = a.events_since(am);
    assert_eq!(orbs(&ev), vec![7], "orbs with mob_drops false");
    let items: Vec<String> = dropped(&a, &ev).into_iter().map(|(s, _, _)| s).collect();
    assert_eq!(items, vec!["3xdirt"], "items with mob_drops false");
    a.assert_healthy();
}

/// VANILLA: KEEP_INVENTORY true: `getBaseExperienceReward` is 0 (no orb)
///   and `dropEquipment` drops nothing; `restoreFrom` transfers inventory
///   and XP (level 5 kept).
/// EXPECT: no orb, no item entity; after respawn SetExperience level 5 and
///   the dirt still in hotbar slot 0.
/// DETECTS: orbs dropped although XP is kept (duplication), items dropped.
async fn keep_inventory_true(b: &Backend) {
    let (a, d) = setup(b).await;
    arm(b, &a, &d, &[(HOTBAR0, "dirt", 3)]).await;
    gamerule(b, &a, "keep_inventory", "true").await;
    set_level(b, &a, 5).await;
    let am = a.mark();
    kill_d(b, &a, &d).await;
    let ev = a.events_since(am);
    assert_eq!(orbs(&ev), Vec::<i32>::new(), "orbs with keep_inventory");
    assert_eq!(dropped(&a, &ev), vec![], "items with keep_inventory");
    let rev = respawn(b, &d).await;
    let lvl = rev.iter().find_map(|e| match e.pkt {
        Cb::Experience { level, .. } => Some(level),
        _ => None,
    });
    assert_eq!(lvl, Some(5), "experience level after respawn");
    assert_eq!(slot_show(&d, HOTBAR0), "3xdirt", "kept hotbar stack");
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: `destroyVanishingCursedItems` runs only when KEEP_INVENTORY is
///   false: the cursed stack is removed (not dropped) while others drop;
///   with KEEP_INVENTORY true nothing is destroyed and the cursed sword
///   survives the respawn.
/// EXPECT: false: items seen by A = [3xdirt] only, and the respawned
///   inventory is empty. true: no items, sword still in hotbar slot 0.
/// DETECTS: cursed items dropped, curse applied despite keep_inventory.
async fn vanishing_curse(b: &Backend, keep: bool) {
    let (a, d) = setup(b).await;
    arm(b, &a, &d, &[(HOTBAR0, "diamond_sword", 1), (9, "dirt", 3)]).await;
    if keep {
        gamerule(b, &a, "keep_inventory", "true").await;
    }
    admin(
        b,
        &a,
        &format!("enchant {DEFENDER} minecraft:vanishing_curse 1"),
        "Applied enchantment",
        "commands.enchant.success.single[",
    )
    .await;
    b.tick_bulk(2).await;
    let am = a.mark();
    kill_d(b, &a, &d).await;
    let items: Vec<String> = dropped(&a, &a.events_since(am))
        .into_iter()
        .map(|(s, _, _)| s)
        .collect();
    respawn(b, &d).await;
    let st = d.st();
    let inv: Vec<String> = st
        .inventory
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.is_empty())
        .map(|(i, s)| format!("{i}:{}", s.name()))
        .collect();
    drop(st);
    if keep {
        assert_eq!(
            items,
            Vec::<String>::new(),
            "keep_inventory: nothing dropped"
        );
        assert_eq!(
            inv,
            vec!["9:dirt".to_string(), "36:diamond_sword".to_string()],
            "keep_inventory: cursed sword kept"
        );
    } else {
        assert_eq!(items, vec!["3xdirt"], "only the uncursed stack drops");
        assert_eq!(inv, Vec::<String>::new(), "respawned inventory");
    }
    a.assert_healthy();
    d.assert_healthy();
}
async fn vanishing_curse_destroyed(b: &Backend) {
    vanishing_curse(b, false).await;
}
async fn vanishing_curse_kept(b: &Backend) {
    vanishing_curse(b, true).await;
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $f:ident)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            let b = Backend::smolmc(Spec::survival()).await;
            $f(&b).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            $f(&b).await;
        }
    )*};
}

cases! {
    (death_drops_hotbar_main_armor_offhand, stock_death_drops_hotbar_main_armor_offhand, drops_every_section),
    (death_drop_origin_eye_minus_0_3_toss_0_2, stock_death_drop_origin_eye_minus_0_3_toss_0_2, drop_origin_and_motion),
    (empty_inventory_drops_nothing, stock_empty_inventory_drops_nothing, empty_inventory_no_drops),
    (xp_drop_level_0_no_orbs, stock_xp_drop_level_0_no_orbs, xp_level_0),
    (xp_drop_level_1_one_orb_7, stock_xp_drop_level_1_one_orb_7, xp_level_1),
    (xp_drop_level_3_orbs_17_3_1, stock_xp_drop_level_3_orbs_17_3_1, xp_level_3),
    (xp_drop_level_14_total_98, stock_xp_drop_level_14_total_98, xp_level_14),
    (xp_drop_level_15_capped_100, stock_xp_drop_level_15_capped_100, xp_level_15),
    (xp_drop_level_30_capped_100, stock_xp_drop_level_30_capped_100, xp_level_30),
    (mob_drops_false_does_not_affect_players, stock_mob_drops_false_does_not_affect_players, mob_drops_false_player_still_drops),
    (keep_inventory_true_no_orbs_no_items, stock_keep_inventory_true_no_orbs_no_items, keep_inventory_true),
    (vanishing_curse_item_destroyed_on_death, stock_vanishing_curse_item_destroyed_on_death, vanishing_curse_destroyed),
    (vanishing_curse_kept_with_keep_inventory, stock_vanishing_curse_kept_with_keep_inventory, vanishing_curse_kept),
}
