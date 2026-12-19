//! Wandering-trader lifecycle: summon pairing, the default zero
//! despawn-delay, the `DespawnDelay` NBT countdown, its `isTrading` gate,
//! the interact negative branches and the distance/idle despawn gates
//! (Awaiting validation).
//!
//! Already covered elsewhere and not repeated: trader attributes
//! (`attr_base_matrix.rs`), leash refusal (`edge_leash_matrix.rs`), loot
//! table (`edge_loot2_rows.rs`), trader-llama despawn-delay NBT override
//! (`edge_tame2_llama.rs` — a DIFFERENT class, `TraderLlama`, default
//! 47999 and a `!isTamed()` gate).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/npc/wanderingtrader/WanderingTrader.java:53-55`:
//!   `DEFAULT_DESPAWN_DELAY = 0`, field `despawnDelay = 0`; `:199-212`:
//!   `aiStep` → `maybeDespawn` discards only when
//!   `despawnDelay > 0 && !isTrading() && --despawnDelay == 0`
//!   (pre-decrement).
//! - `world/entity/Mob.java:758-777`: the instant-despawn path needs
//!   `distSqr > despawnDistance²` and the idle path `noActionTime > 600` +
//!   `nextInt(800) == 0` + `distSqr > noDespawnDistance²`; BOTH additionally
//!   require `removeWhenFarAway`, which `WanderingTrader.java:146-148`
//!   overrides to `false`. `MobCategory.java:8`: CREATURE
//!   despawnDistance 128; `MobCategory.java:16`: noDespawnDistance 32.
//! - `world/entity/npc/wanderingtrader/WanderingTrader.java:98-119`
//!   `mobInteract`: opens the trade screen only when the hand is not a
//!   `VILLAGER_SPAWN_EGG`, the trader is alive, `!isTrading()` and
//!   `!isBaby()`; otherwise `super.mobInteract`
//!   (`world/entity/Mob.java:1285-1287`, `InteractionResult.PASS`, no
//!   packets).
//! - `world/entity/AgeableMob.java:176-184` reads the `Age` int tag;
//!   `WanderingTrader.java:137-143` then clamps
//!   `setAge(Math.max(0, getAge()))` — a negative `Age` becomes 0 on load,
//!   so the baby branch is unreachable through `/summon` (excluded, cited
//!   in the area doc).
//!
//! SmolMC masks: `/summon` knows only the 21-kind `MobKind` roster
//! (`crates/sessions/src/replication/mobs.rs:44-99`), none of them a
//! wandering trader, so every scenario
//! fails there at the summon precondition with `commands.summon.failed`
//! (MISSING); the stock witness carries the contract.

use super::edge_npc_trader_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::vanilla;

/// VANILLA: `WanderingTrader.java:53-55` (`despawnDelay = 0` for a summon —
/// `SummonCommand` NBT absent), `:207-212` (`maybeDespawn` requires
/// `despawnDelay > 0`), `Mob.java:758-777` + `:146-148`
/// (`removeWhenFarAway == false` blocks both despawn paths).
/// PATH: `/summon minecraft:wandering_trader` → AddEntity pairing →
/// 200 server ticks (first entity tick = summon tick + 1).
/// EXPECT: the trader stays paired; no `RemoveEntities` names it within
/// 200 ticks.
/// WHY: the countdown gate `despawnDelay > 0` is false forever at the
/// default 0; 200 ticks also exceeds any plausible short countdown.
/// DETECTS: a summoned trader that despawns on its own (wrong default),
/// distance/idle despawn of a stationary trader.
/// LIMITS: the trader wanders (random-stroll goal, `WanderingTrader.java:82`);
/// only its removal is asserted, not its position.
async fn trader_summon_pairs_and_never_despawns(b: &Backend) {
    let c = op_player(b, "TraderWitness", SPAWN).await;
    b.freeze().await;
    let kind = vanilla::entity_type("wandering_trader");
    let (t_add, id, pos) = summon_trader(b, &c, "{}").await;
    assert_eq!(pos, [SPAWN[0] + 2.0, SPAWN[1], SPAWN[2]]);

    let mark = c.mark();
    step(b, 200).await;
    let ev = c.events_since(mark);
    assert_eq!(
        removed_at(&ev, id),
        None,
        "summoned trader #{id} despawned within 200 ticks; vanilla keeps it \
         (despawnDelay default 0, WanderingTrader.java:53-55,207-212):\n{}",
        fmt_events(&ev)
    );
    // Positive control: the trader is still tracked at the end (scoped
    // guard — `assert_healthy` re-locks `st()`).
    {
        let st = c.st();
        assert!(
            st.entities.contains_key(&id),
            "trader #{id} lost from tracking (AddEntity tick {t_add}, kind {kind})"
        );
    }
    c.assert_healthy();
}

/// VANILLA: `WanderingTrader.java:137-143`
/// (`readAdditionalSaveData`: `despawnDelay = getIntOr("DespawnDelay", 0)`;
/// summon NBT reaches it via `SummonCommand.createEntity` →
/// `EntityType.loadEntityRecursive` → `Entity.load`, cited in
/// `edge_persist_stock.rs`), `:199-212` (`maybeDespawn`: pre-decrement,
/// discard when it hits 0).
/// PATH: `/summon minecraft:wandering_trader … {DespawnDelay:5}` →
/// AddEntity at tick T → first entity tick T+1 → five decrements at
/// T+1..T+5.
/// EXPECT: no `RemoveEntities` before T+5; exactly at T+5.
/// WHY: `--despawnDelay == 0` fires on the fifth decrement (5 → 0), the
/// entity's first tick is the tick after its AddEntity (summon runs between
/// ticks, `edge_drops_support` timing model).
/// DETECTS: off-by-one countdown (T+4/T+6), NBT tag ignored (no despawn),
/// countdown that never stops.
/// LIMITS: position drifts while counting down (no NoAI); only removal is
/// asserted.
async fn trader_despawn_delay_nbt_counts_down_exactly(b: &Backend) {
    let c = op_player(b, "TraderCountdown", SPAWN).await;
    b.freeze().await;
    let (t_add, id, _pos) = summon_trader(b, &c, "{DespawnDelay:5}").await;

    let mark = c.mark();
    let ev = wait(b, &c, mark, 20, "trader removal after 5 decrements", |ev| {
        removed_at(ev, id).is_some()
    })
    .await;
    let at = removed_at(&ev, id).expect("wait returned on removal");
    assert_eq!(
        at,
        t_add + 5,
        "vanilla discards the trader exactly 5 entity ticks after its Add \
         entity tick {t_add} (DespawnDelay:5, WanderingTrader.java:207-212); \
         removed at {at}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `WanderingTrader.java:98-119` (`mobInteract` →
/// `setTradingPlayer` :111 + `openTradingScreen` :112), `AbstractVillager.
/// java:107-109` (`isTrading` = tradingPlayer != null), `:207-212`
/// (`maybeDespawn` gate `!isTrading()`), `MerchantMenu.removed`
/// (`world/inventory/MerchantMenu.java:160-162`: closing sets
/// tradingPlayer null).
/// PATH: summon `{DespawnDelay:5}` → interact (empty hand) → merchant
/// screen opens (trading player set) → 30 ticks → close window → wait.
/// EXPECT: no `RemoveEntities` during the 30-tick trading window (5 < 30:
/// without the gate it would expire at T+5); after the close, the trader is
/// removed within a bounded window.
/// WHY: `despawnDelay > 0 && !isTrading() && …` — the countdown freezes
/// while a player trades.
/// DETECTS: a countdown that ignores the trading gate, an interact that
/// fails to set the trading player, a screen that never opens.
/// LIMITS: the exact resume tick after the close is not pinned (stock
/// packet-processing order relative to the step boundary); offer CONTENT is
/// RNG pool selection — only the count and field contract are asserted
/// (see `edge_npc_trader_trade.rs`).
async fn trader_despawn_delay_pauses_while_trading(b: &Backend) {
    let c = op_player(b, "TraderGate", SPAWN).await;
    b.freeze().await;
    let (_t_add, id, _pos) = summon_trader(b, &c, "{DespawnDelay:5}").await;

    // Interact with an empty hand.
    let mark = c.mark();
    c.send(out::interact(id, 0, [0.0, 1.0, 0.0], false));
    let ev = wait(b, &c, mark, 20, "merchant screen on interact", |ev| {
        !merchant_screens(ev).is_empty()
    })
    .await;
    let screens = merchant_screens(&ev);
    assert_eq!(
        screens.len(),
        1,
        "one merchant screen expected:\n{}",
        fmt_events(&ev)
    );
    let window = screens[0].1;
    let _ = assert_offers_for(&ev, window, 9);

    // 30 ticks of trading: the countdown must stay frozen.
    let mark = c.mark();
    step(b, 30).await;
    let ev = c.events_since(mark);
    assert_eq!(
        removed_at(&ev, id),
        None,
        "trader #{id} despawned while trading; vanilla freezes the \
         countdown (WanderingTrader.java:207-212 `!isTrading()`):\n{}",
        fmt_events(&ev)
    );

    // Close the window; the countdown resumes and the trader is removed.
    c.send(out::container_close(window));
    let mark = c.mark();
    let ev = wait(
        b,
        &c,
        mark,
        10,
        "removal after closing the trade window",
        |ev| removed_at(ev, id).is_some(),
    )
    .await;
    assert!(
        removed_at(&ev, id).is_some(),
        "trader #{id} survived the closed trade window:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `WanderingTrader.java:101` (first conjunct
/// `!itemStack.is(Items.VILLAGER_SPAWN_EGG)`): interacting while holding a
/// villager spawn egg falls to `super.mobInteract`
/// (`Mob.java:1285-1287`, PASS, no packets), while the same interact with
/// an empty hand opens the screen (`:106-115`).
/// PATH: summon adult trader → `/give` the player a villager spawn egg →
/// interact (egg in hand) → wait → clear → interact (empty hand) → wait.
/// EXPECT: the egg interact produces no `OpenScreen` and no merchant-offers
/// packet; the empty-hand control produces both.
/// WHY: the egg branch is a real vanilla rejection path; the control proves
/// the interact mechanism and the trader were live in the same scenario.
/// DETECTS: a missing egg guard (screen opens with an egg), a broken
/// interact path (no screen even for the control).
/// LIMITS: `/clear` reply key is the vanilla `commands.clear.success…`
/// family; the held slot is slot 0 (fresh inventory: the egg lands there).
async fn trader_interact_with_spawn_egg_opens_no_screen(b: &Backend) {
    let c = op_player(b, "TraderEgg", SPAWN).await;
    b.freeze().await;
    let (_t_add, id, _pos) = summon_trader(b, &c, "{}").await;

    give_items(b, &c, "TraderEgg", "villager_spawn_egg", 1).await;

    // Negative: egg in hand → no screen.
    let mark = c.mark();
    c.send(out::interact(id, 0, [0.0, 1.0, 0.0], false));
    step(b, 10).await;
    let ev = c.events_since(mark);
    assert!(
        merchant_screens(&ev).is_empty(),
        "interact with a villager spawn egg opened a merchant screen; \
         vanilla rejects it (WanderingTrader.java:101):\n{}",
        fmt_events(&ev)
    );
    assert!(
        offer_packets(&ev).is_empty(),
        "interact with a villager spawn egg sent merchant offers:\n{}",
        fmt_events(&ev)
    );

    // Control: empty hand → screen opens.
    cmd(
        b,
        &c,
        "clear TraderEgg minecraft:villager_spawn_egg",
        "commands.clear.success.single",
    )
    .await;
    let mark = c.mark();
    c.send(out::interact(id, 0, [0.0, 1.0, 0.0], false));
    let ev = wait(
        b,
        &c,
        mark,
        20,
        "merchant screen on empty-hand control",
        |ev| !merchant_screens(ev).is_empty(),
    )
    .await;
    let screens = merchant_screens(&ev);
    assert_eq!(
        screens.len(),
        1,
        "control screen expected:\n{}",
        fmt_events(&ev)
    );
    let _ = assert_offers_for(&ev, screens[0].1, 9);
    c.assert_healthy();
}

/// VANILLA: `Mob.java:758-777` — instant despawn needs
/// `distSqr > 128²` (CREATURE despawnDistance, `MobCategory.java:8`) and
/// the idle path `noActionTime > 600` + `nextInt(800) == 0` +
/// `distSqr > 32²` (`MobCategory.java:16`); both require
/// `removeWhenFarAway`, false for the trader
/// (`WanderingTrader.java:146-148`).
/// PATH: summon trader → move the player 130 blocks away (inside the
/// 10-chunk simulation/tracking range, so the trader keeps ticking and
/// stays paired) → 700 ticks.
/// EXPECT: no `RemoveEntities` for the trader.
/// WHY: at 130 blocks both distance gates are active (16900 > 16384) and
/// 700 ticks push `noActionTime` past 600; `removeWhenFarAway == false`
/// blocks both branches unconditionally.
/// DETECTS: distance despawn and idle despawn of a wandering trader.
/// LIMITS: the `nextInt(800)` idle roll may or may not fire within the
/// window — the assertion holds either way because the gate is false; the
/// trader keeps wandering (ambient/wander packets ignored).
async fn trader_never_despawns_when_player_far_away(b: &Backend) {
    let c = op_player(b, "TraderFar", SPAWN).await;
    b.freeze().await;
    let (_t_add, id, _pos) = summon_trader(b, &c, "{}").await;

    // Setup: move the witness 131 blocks east — strictly past the CREATURE
    // instant-despawn radius of 128 (16641 > 16384, `Mob.java:765-766`) and
    // inside the 10-chunk simulation/tracking range, so the trader keeps
    // ticking and stays paired (stock console `tp`, SmolMC move packet —
    // via `place`).
    place(b, &c, "TraderFar", [131.5, 64.0, 0.5]).await;

    let mark = c.mark();
    step(b, 700).await;
    let ev = c.events_since(mark);
    assert_eq!(
        removed_at(&ev, id),
        None,
        "trader #{id} despawned 130 blocks from the player; vanilla's both \
         despawn paths require removeWhenFarAway (Mob.java:758-777, \
         WanderingTrader.java:146-148):\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual! {
    smol_trader_summon_never_despawns / stock_trader_summon_never_despawns => trader_summon_pairs_and_never_despawns();
    smol_trader_despawn_delay_exact / stock_trader_despawn_delay_exact => trader_despawn_delay_nbt_counts_down_exactly();
    smol_trader_despawn_delay_paused_while_trading / stock_trader_despawn_delay_paused_while_trading => trader_despawn_delay_pauses_while_trading();
    smol_trader_spawn_egg_no_screen / stock_trader_spawn_egg_no_screen => trader_interact_with_spawn_egg_opens_no_screen();
    smol_trader_far_away_never_despawns / stock_trader_far_away_never_despawns => trader_never_despawns_when_player_far_away();
}
