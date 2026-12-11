//! Shared support for the `entities::edge_fish2_*` slice: fishing loot
//! categories, the open-water treasure gate, Lure / Luck-of-the-Sea bounds and
//! the per-angler bobber limit (Awaiting validation).
//!
//! Every expectation lives in the scenario modules and is derived from
//! `unz/` (line citations there). This module only:
//! - pins the deterministic loot-table item sets as data anchors
//!   (`unz/data/minecraft/loot_table/gameplay/fishing/{fish,junk,treasure}.json`);
//! - drives dual-backend setup (weather, luck effect, enchanted rod, water
//!   pools) through the proven `edge_drops_support` command path;
//! - casts, waits for `DATA_BITING` (bounded), retrieves and reads back the
//!   dropped item / orb / rod wear.
//!
//! Reused from `edge_drops_support` (not duplicated here): `dual!`,
//! `op_player`, `place`, `cmd`, `inventory`, `clear`, `step`, `wait`,
//! `added`, `removed_at`, `SPAWN`, `DATA_8`.

use super::edge_drops_support::{DATA_8, cmd};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, Stack, out};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

// ---------------------------------------------------------------------------
// Loot-table data anchors (deterministic; NOT RNG outcomes)
// ---------------------------------------------------------------------------

/// `unz/data/minecraft/loot_table/gameplay/fishing/fish.json`: pool rolls=1,
/// 4 entries — cod (weight 60), salmon (25), tropical_fish (2), pufferfish
/// (13). No entry carries a `quality`, so within-category selection is
/// luck-independent (`UniformContainerBase.java:22` DEFAULT_QUALITY = 0).
pub(super) const FISH_ITEMS: [&str; 4] = ["cod", "salmon", "tropical_fish", "pufferfish"];

/// `unz/data/minecraft/loot_table/gameplay/fishing/junk.json`: pool rolls=1,
/// 13 entries. Twelve apply outside the jungle biomes; `bamboo` (weight 10)
/// carries a `location_check` condition restricted to `minecraft:jungle`,
/// `minecraft:sparse_jungle` and `minecraft:bamboo_jungle`, so a flat-world
/// angler can never roll it. `ink_sac` has no `weight` field
/// (`UniformContainerBase.java:36` default 1) and a `set_count` 10 modifier.
pub(super) const JUNK_ITEMS: [&str; 12] = [
    "lily_pad",
    "leather_boots",
    "leather",
    "bone",
    "potion",
    "string",
    "fishing_rod",
    "bowl",
    "stick",
    "ink_sac",
    "tripwire_hook",
    "rotten_flesh",
];

/// The one junk entry excluded outside the jungle biomes
/// (`junk.json` bamboo `location_check` condition). Asserted as a negative.
pub(super) const JUNK_BIOME_GATED: &str = "bamboo";

/// `unz/data/minecraft/loot_table/gameplay/fishing/treasure.json`: pool
/// rolls=1, 6 entries, all default weight 1 — name_tag, saddle, bow,
/// fishing_rod, book, nautilus_shell. bow / fishing_rod / book carry
/// `set_damage` + `enchant_with_levels` 30 (`#minecraft:on_random_loot`)
/// modifiers.
///
/// WIRE TRANSFORMATION (traced): `enchant_with_levels` runs
/// `EnchantmentHelper.enchantItem`
/// (`functions/EnchantWithLevelsFunction.java` `run` ->
/// `EnchantmentHelper.java:608-624`), which REPLACES a `book` stack with
/// `new ItemStack(Items.ENCHANTED_BOOK)` (`:611-613`) before applying the
/// selected enchantments — so the treasure `book` entry drops as
/// `enchanted_book` on the wire (observed live: `edge_fish2_stock3.log`,
/// luck-85 open-water catch #2). `selectEnchantment:626-638` can also
/// return an empty list (non-`ENCHANTABLE` items), so an enchanted_book /
/// bow / fishing_rod may carry no enchantments at all.
pub(super) const TREASURE_ITEMS: [&str; 6] = [
    "name_tag",
    "saddle",
    "bow",
    "fishing_rod",
    "book",
    "nautilus_shell",
];

/// The six treasure-table item names as they can appear on the wire
/// (`book` -> `enchanted_book`, `EnchantmentHelper.enchantItem:611-613`).
pub(super) const TREASURE_WIRE_ITEMS: [&str; 6] = [
    "name_tag",
    "saddle",
    "bow",
    "fishing_rod",
    "enchanted_book",
    "nautilus_shell",
];

/// Treasure-wire names that NO other category can produce — the sound
/// "never drops" set when the treasure gate is shut or the junk table is
/// excluded. `fishing_rod` is deliberately absent: the junk table (weight
/// 2, `set_damage` 0..0.9) and the treasure table both contain it, so a
/// `fishing_rod` drop is ambiguous by name alone.
pub(super) const TREASURE_ONLY_WIRE: [&str; 5] = [
    "name_tag",
    "saddle",
    "bow",
    "enchanted_book",
    "nautilus_shell",
];

/// The junk-table names no other table produces (the 12 junk items minus
/// `fishing_rod`) — the sound "junk table excluded" set at total luck >= 5.
pub(super) const JUNK_ONLY_WIRE: [&str; 11] = [
    "lily_pad",
    "leather_boots",
    "leather",
    "bone",
    "potion",
    "string",
    "bowl",
    "stick",
    "ink_sac",
    "tripwire_hook",
    "rotten_flesh",
];

pub(super) fn is_fish(name: &str) -> bool {
    FISH_ITEMS.contains(&name)
}
pub(super) fn is_junk(name: &str) -> bool {
    JUNK_ITEMS.contains(&name)
}
pub(super) fn is_treasure_wire(name: &str) -> bool {
    TREASURE_WIRE_ITEMS.contains(&name)
}
pub(super) fn is_treasure_only(name: &str) -> bool {
    TREASURE_ONLY_WIRE.contains(&name)
}
pub(super) fn is_junk_only(name: &str) -> bool {
    JUNK_ONLY_WIRE.contains(&name)
}
/// The distinct item names a non-jungle flat-world retrieve can ever
/// produce: 4 fish + 12 junk + 6 treasure-wire names, with `fishing_rod`
/// shared by the junk and treasure tables — 21 distinct names in total
/// (`fishing.json` nests these three tables with weights 85 / 10 / 5 and
/// the treasure table behind the open-water gate; the treasure `book`
/// entry drops as `enchanted_book`).
pub(super) fn is_catchable(name: &str) -> bool {
    is_fish(name) || is_junk(name) || is_treasure_wire(name)
}

/// `FishingHook.java:62-63,120-123`: `DATA_HOOKED_ENTITY` is defined first
/// (index 8, after `Entity`'s eight base accessors) and `DATA_BITING`
/// second — entity-data index 9 carries the biting boolean.
pub(super) const DATA_BITING: u8 = 9;

// ---------------------------------------------------------------------------
// Setup fixtures (preconditions only)
// ---------------------------------------------------------------------------

/// Fills `a..b` inclusive with water source blocks. SmolMC through the
/// in-process terrain API (the `fishing_deep.rs` pool primitive); stock
/// through console `fill` (`FillCommand`, `commands.fill.success` family —
/// `Successfully filled` is waited on by `Stock::fill`).
pub(super) async fn fill_water(b: &Backend, a: [i32; 3], z: [i32; 3]) {
    match b {
        Backend::SmolMc(s) => {
            for x in a[0]..=z[0] {
                for y in a[1]..=z[1] {
                    for zz in a[2]..=z[2] {
                        s.fixture_block([x, y, zz], "water", &[("level", "0")])
                            .await;
                    }
                }
            }
        }
        Backend::Stock(s) => {
            s.fill(a, z, "minecraft:water[level=0]").await;
        }
    }
    b.quiet().await;
}

/// The open-water body for the treasure-gate tests: x [-4, 4], z [-1, 19],
/// two source-water layers (y 62-63) over the flat world's dirt/grass, with
/// the angler at `SPAWN` [0.5, 64, 0.5] facing south. A pitch-80 cast from
/// the spawn lands a couple of blocks south (measured on live stock: the
/// bobber rests at z ≈ 2.19, `edge_fish2_probe2.log`), and the SmolMC
/// bobber has been observed sliding ~14 blocks (`fishing_deep.rs` POOL
/// comment), so the body spans both landing zones. Wherever the bobber
/// rests inside it, `calculateOpenWater` (`FishingHook.java:402-427`) sees
/// four uniform layers — INSIDE_WATER at y 62/63 (source water, empty
/// collision shape, `getOpenWaterTypeForBlock:435-445`) and ABOVE_WATER
/// (air) at y 64/65 — and the treasure gate opens: the 5x5 window of a rest
/// block anywhere in z [1, 17] stays inside the body.
///
/// The z = -1..0 rows deliberately cover the angler's OWN block: the rest
/// block's window reaches ~0.3 blocks north of the angler's z (rest z ≈
/// angler z + 1.7, window = rest ± 2), so the gate cannot open unless the
/// pool includes the angler's column. Both backends keep an idle player at
/// their placed pose (stock: the server does not move players without
/// movement packets; SmolMC: the pose is client-driven and the drowning
/// check is `eyes_in_water` — `replication/combat.rs:1256` — while the
/// angler's eyes stay at y ≈ 65.6 in air), so standing over the water is
/// inert here.
pub(super) async fn open_water_pool(b: &Backend) {
    fill_water(b, [-4, 62, -1], [4, 63, 19]).await;
}

/// The closed-water body for the gate negatives: ONE source-water layer at
/// y 63 (the grass layer), x [-2, 2], z [1, 15]. Wherever the bobber rests
/// inside it, `calculateOpenWater`'s y = -1 layer is the dirt block below —
/// neither air, lily pad, nor source water — so
/// `getOpenWaterTypeForBlock` returns INVALID and the layer loop returns
/// false (`FishingHook.java:419-420`): the treasure gate stays shut even
/// though the bobber genuinely bites in water.
pub(super) async fn one_deep_puddle(b: &Backend) {
    fill_water(b, [-2, 63, 1], [2, 63, 15]).await;
}

/// `/weather clear 1000000` (`WeatherCommand.setClear` ->
/// `MinecraftServer.setWeatherParameters(clearTime, 0, false, false)`; the
/// reply key is `commands.weather.set.clear`). `ServerLevel.advanceWeatherCycle`
/// holds `raining = false` and pins both other timers while
/// `clearWeatherTime > 0`, so every tick of the bounded test runs dry:
/// `catchingFish`'s rain branch (`FishingHook.java:312-314`) can never raise
/// `fishingSpeed` above 1, and the flat world's open sky keeps
/// `canSeeSky(above)` true so the -1 branch (`:316-318`) never fires either.
/// 1000000 ticks far exceeds every bounded wait in this slice.
pub(super) async fn clear_weather(b: &Backend, c: &Client, _name: &str) {
    cmd(b, c, "weather clear 1000000", "commands.weather.set.clear").await;
}

/// `/effect give <name> minecraft:luck 100000 <amplifier>`
/// (`EffectCommands.giveEffect`; reply `commands.effect.give.success.single`).
/// The LUCK effect adds `Attributes.LUCK` by `1.0 * (amplifier + 1)`
/// (`MobEffects.java:41` + `MobEffect.AttributeTemplate.create:216-217`), so
/// `Player.getLuck()` (`Player.java:1834`) reads back `amplifier + 1`. That
/// value is one of the two summands of the fishing loot luck
/// (`FishingHook.retrieve:469`: `this.luck + owner.getLuck()`).
pub(super) async fn give_luck(b: &Backend, c: &Client, name: &str, amplifier: u8) {
    cmd(
        b,
        c,
        &format!("effect give {name} minecraft:luck 100000 {amplifier}"),
        "commands.effect.give.success.single",
    )
    .await;
}

/// Clears the inventory and gives hotbar.0 a `minecraft:fishing_rod`
/// carrying exactly `enchantments={{"minecraft:{ench}":{level}}}` through
/// `/give` (`GiveCommand`: `give <targets> <item> [count]`,
/// `ItemArgument` component syntax; reply
/// `commands.give.success.single`), then proves the setup over the wire:
/// the authoritative inventory snapshot must show the rod in menu slot 36
/// with the `minecraft:enchantments` component holding exactly
/// (ench registry id, level) — the same read-back pattern as
/// `combat/edge_enchant_support.rs::equip`.
///
/// TRAP (defect ENT-edge_fish2-03): the target argument of
/// `/item replace` is NOT usable on SmolMC at all. Vanilla names that
/// argument `"target"` (`server/commands/item/ItemCommands.java:64`
/// `ArgProvider.buildList("target", ...)`,
/// `EntityItemAccessor.java:27`), while SmolMC's handler resolves
/// `ctx.entities("targets")` (`commands/combat.rs:281`), which never
/// matches the graph's argument — every variant (player name, `@s`,
/// `weapon.mainhand`, with or without components) fails with
/// `argument.entity.notfound.entity` (probe evidence:
/// `edge_fish2_smol1.log` + `scratch_item_replace_probe` run,
/// 2026-12-10). `/give` uses the vanilla `"targets"` argument name
/// (`GiveCommand.java:40`), parses the component list
/// (`commands/item_arg.rs:404`) and replies the vanilla key, so it is
/// the portable equip path here.
pub(super) async fn equip_enchanted_rod(
    b: &Backend,
    c: &Client,
    name: &str,
    ench: &str,
    level: i32,
) {
    super::edge_drops_support::clear(b, c, name).await;
    cmd(
        b,
        c,
        &format!(
            "give {name} minecraft:fishing_rod[enchantments={{\"minecraft:{ench}\":{level}}}] 1"
        ),
        "commands.give.success.single",
    )
    .await;
    b.refresh_inventory(c).await;
    let ench_id = c
        .st()
        .registry_index("minecraft:enchantment", &format!("minecraft:{ench}"))
        .unwrap_or_else(|| panic!("synced minecraft:enchantment registry lacks {ench}"));
    let (got_name, got_ench): (String, Vec<(i32, i32)>) = {
        let st = c.st();
        let stack = st.inventory.get(36).cloned().unwrap_or_default();
        (
            stack.name().to_owned(),
            stack
                .components
                .iter()
                .filter_map(|(id, comp)| match comp {
                    crate::vanilla_likeness::harness::packets::Component::Enchantments(e)
                        if *id == vanilla::component_id("enchantments") =>
                    {
                        Some(e.clone())
                    }
                    _ => None,
                })
                .flatten()
                .collect(),
        )
    };
    assert!(
        got_name == "fishing_rod" && got_ench == vec![(ench_id, level)],
        "PRECONDITION: slot 36 must hold fishing_rod with enchantments {ench} {level} \
         (registry id {ench_id}); got {got_name} {got_ench:?}"
    );
}

// ---------------------------------------------------------------------------
// Cast / bite / retrieve drivers
// ---------------------------------------------------------------------------

/// Casts the main-hand rod at the given pitch and returns
/// (AddEntity tick, bobber id), asserting exactly one bobber spawned.
pub(super) async fn cast_rod(b: &Backend, c: &Client, seq: i32, pitch: f32) -> (u64, i32) {
    let mark = c.mark();
    c.send(out::use_item(0, seq, 0.0, pitch));
    b.quiet().await;
    b.tick(1).await;
    let ev = c.events_since(mark);
    let hooks = super::edge_drops_support::added(&ev, vanilla::entity_type("fishing_bobber"));
    assert_eq!(
        hooks.len(),
        1,
        "exactly one fishing_bobber AddEntity after cast #{seq}:\n{}",
        fmt_events(&ev)
    );
    let (tick, id, _, _) = hooks[0];
    (tick, id)
}

/// True when any event since `mark` carries `DATA_BITING = true` for `hook`.
pub(super) fn biting_in(ev: &[Event], hook: i32) -> bool {
    ev.iter().any(|e| {
        matches!(
            &e.pkt,
            Cb::EntityData { id, values }
                if *id == hook
                    && values
                        .iter()
                        .any(|(k, v)| *k == DATA_BITING && matches!(v, MetaValue::Bool(true)))
        )
    })
}

/// Tick of the first `DATA_BITING = true` event for `hook`.
pub(super) fn bite_tick(ev: &[Event], hook: i32) -> Option<u64> {
    ev.iter().find_map(|e| match &e.pkt {
        Cb::EntityData { id, values } if *id == hook => values
            .iter()
            .any(|(k, v)| *k == DATA_BITING && matches!(v, MetaValue::Bool(true)))
            .then_some(e.tick),
        _ => None,
    })
}

/// Bounded chunked wait for `DATA_BITING = true`: steps `chunk` ticks at a
/// time (stock `tick step chunk`, SmolMC virtual ticks) and polls after each
/// chunk, so a loot-set scenario costs ~max/chunk console round-trips instead
/// of one per tick. Detection can only lag the true bite tick by < chunk,
/// which is safe for the nibble window (>= 20 ticks,
/// `FishingHook.java:364`) and never falsifies a lower-bound assertion.
/// For exact-tick window assertions use `edge_drops_support::wait` instead.
pub(super) async fn wait_bite_chunked(
    b: &Backend,
    c: &Client,
    hook: i32,
    mark: usize,
    max: u64,
    chunk: u64,
) -> Vec<Event> {
    let mut stepped = 0u64;
    loop {
        if biting_in(&c.events_since(mark), hook) {
            return c.events_since(mark);
        }
        if stepped >= max {
            break;
        }
        let n = chunk.min(max - stepped);
        b.tick_bulk(n).await;
        stepped += n;
    }
    let ev = c.events_since(mark);
    panic!(
        "DATA_BITING (entity-data index {DATA_BITING}) for bobber #{hook} was not set \
         within {max} ticks (stock={}). Vanilla sets it when `timeUntilHooked` reaches \
         <= 0 after `timeUntilLured` (`FishingHook.catchingFish`, \
         FishingHook.java:358-365,390-397): a bobber that never bites never reaches the \
         loot roll of `retrieve` (:468-492).\n{}",
        b.is_stock(),
        fmt_events(&ev[ev.len().saturating_sub(40)..])
    );
}

/// What one retrieve produced, read from the wire.
pub(super) struct Catch {
    /// `RemoveEntities` named the bobber (`FishingHook.retrieve` discards).
    pub hook_removed: bool,
    /// `entity.fishing_bobber.retrieve` played (`FishingRodItem.use:34`).
    pub retrieve_sound: bool,
    /// Number of `item` AddEntities since the retrieve mark.
    pub item_count: usize,
    /// The dropped stack resolved from `ItemEntity.DATA_ITEM` (index 8),
    /// `None` when no item entity appeared or its data never synced.
    pub item: Option<Stack>,
    /// Number of `experience_orb` AddEntities since the retrieve mark.
    pub orb_count: usize,
    /// The orb's synced `DATA_VALUE` (index 8), `None` when no orb appeared.
    pub orb_value: Option<i32>,
}

/// Sends the retrieve `use_item`, lets the packets settle, and reads back
/// everything the retrieve must have produced. `mark` is the client mark
/// taken BEFORE the retrieve packet.
///
/// The dropped stack and the orb value are read from the EVENT stream, not
/// from the client's entity map: on stock 26.3 the angler collects both
/// within ~2 ticks of the drop (observed: `TakeItemEntity` for the orb at
/// the retrieve tick and for the item two ticks later, then
/// `RemoveEntities` — `ExperienceOrb` has no pickup delay and the item
/// spawns 1-2 blocks from the angler), so the entity map drops them again
/// before a post-hoc read could see them. The packets themselves are
/// durable in the event stream.
pub(super) async fn retrieve_and_collect(
    b: &Backend,
    c: &Client,
    hook: i32,
    mark: usize,
    seq: i32,
) -> Catch {
    c.send(out::use_item(0, seq, 0.0, 80.0));
    b.quiet().await;
    b.tick(3).await;
    let ev = c.events_since(mark);
    let hook_removed = super::edge_drops_support::removed_at(&ev, hook).is_some();
    let retrieve_sound = ev
        .iter()
        .any(|e| is_named_sound(e, "entity.fishing_bobber.retrieve"));
    let item_kind = vanilla::entity_type("item");
    let orb_kind = vanilla::entity_type("experience_orb");
    let items = super::edge_drops_support::added(&ev, item_kind);
    let orbs = super::edge_drops_support::added(&ev, orb_kind);

    let mut item = None;
    if let Some(&(_, iid, _, _)) = items.first() {
        b.until(
            c,
            6,
            &format!("dropped item #{iid}'s DATA_ITEM packet"),
            |st| {
                st.events[mark..].iter().any(|e| match &e.pkt {
                    Cb::EntityData { id, values } if *id == iid => values
                        .iter()
                        .any(|(k, v)| *k == DATA_8 && matches!(v, MetaValue::Stack(_))),
                    _ => false,
                })
            },
        )
        .await;
        item = ev.iter().find_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == iid => values.iter().find_map(|(k, v)| {
                (*k == DATA_8).then(|| match v {
                    MetaValue::Stack(s) => s.clone(),
                    other => panic!(
                        "dropped item #{iid} DATA_ITEM (index {DATA_8}) is not a Stack: \
                         {other:?}"
                    ),
                })
            }),
            _ => None,
        });
    }
    let mut orb_value = None;
    if let Some(&(_, oid, _, _)) = orbs.first() {
        b.until(
            c,
            6,
            &format!("experience_orb #{oid}'s DATA_VALUE packet"),
            |st| {
                st.events[mark..].iter().any(|e| match &e.pkt {
                    Cb::EntityData { id, values } if *id == oid => values
                        .iter()
                        .any(|(k, v)| *k == DATA_8 && matches!(v, MetaValue::Int(_))),
                    _ => false,
                })
            },
        )
        .await;
        orb_value = ev.iter().find_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == oid => values.iter().find_map(|(k, v)| {
                (*k == DATA_8).then(|| match v {
                    MetaValue::Int(v) => *v,
                    other => panic!(
                        "experience_orb #{oid} DATA_VALUE (index {DATA_8}) is not an Int: \
                         {other:?}"
                    ),
                })
            }),
            _ => None,
        });
    }
    Catch {
        hook_removed,
        retrieve_sound,
        item_count: items.len(),
        item,
        orb_count: orbs.len(),
        orb_value,
    }
}

/// The rod in hotbar.0 (menu slot 36): its damage, or 0 when the slot holds
/// no damage component.
pub(super) fn rod_damage(c: &Client) -> i32 {
    let st = c.st();
    st.inventory.get(36).and_then(|s| s.damage()).unwrap_or(0)
}

/// A `Cb::Sound` event whose id resolves to `name`, bare or `minecraft:`-
/// prefixed (both spellings occur across the backends).
pub(super) fn is_named_sound(e: &Event, name: &str) -> bool {
    match &e.pkt {
        Cb::Sound { sound, inline, .. } => {
            *sound == vanilla::sound(name)
                || inline.as_deref() == Some(name)
                || inline.as_deref().and_then(|v| v.strip_prefix("minecraft:")) == Some(name)
        }
        _ => false,
    }
}
