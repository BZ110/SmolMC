//! `edge_tax_land_allay` INTERACTION rows — the allay `mobInteract`
//! hand-off contract: GIVE (item into the allay's main hand), TAKE (item
//! back to the player), the busy-hand NO-OP fall-through, and the
//! actor-excluded hand-off SOUND. Status: AWAITING VALIDATION.
//!
//! The wire-index inventory, the equipment/sound-exclusion traces and the
//! SmolMC mask class live in `edge_tax_land_allay_support` and are repeated
//! per test in the VANILLA blocks below.

use super::edge_spawn_support::summon;
use super::edge_tax_land_allay_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{MetaValue, out};
use crate::vanilla_likeness::harness::{Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP_GIVE: &str = "TaxLaAlGive";
const OP_TAKE: &str = "TaxLaAlTake";
const OP_NEG: &str = "TaxLaAlNeg";
const OP_SND_ACTOR: &str = "TaxLaAlSndA";
const OP_SND_OBS: &str = "TaxLaAlSndO";
const OP_DANCE: &str = "TaxLaAlDance";
const OP_DUP: &str = "TaxLaAlDup";
const OP_DUP_OBS: &str = "TaxLaAlDupO";

/// The spawn cell: ~2 blocks east of the operator (within the
/// `isWithinEntityInteractionRange(bounds, 3.0)` gate,
/// `ServerGamePacketListenerImpl.java:2137`), on `smolmc-flat` grass y 63.
const ALLAY_POS: [f64; 3] = [10.5, 64.0, 8.5];
/// The observer cell for the sound rows: 2 blocks further east (inside the
/// `sound.getRange(2.0)` = 32 broadcast range, `SoundEvent.java:40-42`,
/// `PlayerList.broadcast`).
const OBS_POS: [f64; 3] = [12.5, 64.0, 8.5];
/// The jukebox block cell: replaces the flat grass at y 63, ~1.4 blocks from
/// the allay's eye position (inside the JUKEBOX_PLAY listener radius 10,
/// `GameEvent.java:48` + `Allay.java:109`) and ~2.6 blocks from the operator
/// (inside the block-interaction range of `handleUseItemOn`).
const JUKEBOX_BLOCK: [i32; 3] = [11, 63, 8];

/// VANILLA: handing an item to an empty-handed allay moves ONE of them
/// into the allay's main hand. `Allay.mobInteract`
/// (`unz/net/minecraft/world/entity/animal/allay/Allay.java:286-293`): the
/// `itemInHand.isEmpty() && !interactionItem.isEmpty()` branch does
/// `itemToGive = interactionItem.copyWithCount(1)` (:287),
/// `setItemInHand(MAIN_HAND, itemToGive)` (:289),
/// `removeInteractionItem(player, …)` → `interactionItem.consume(1, player)`
/// (:284,483-485), then plays `ALLAY_ITEM_GIVEN` and sets `LIKED_PLAYER`.
/// The held item is wire-visible as equipment: `LivingEntity.detectEquipmentUpdates`
/// (`LivingEntity.java:3093-3103`) → `handleEquipmentChanges` (:3180-3190)
/// → `ClientboundSetEquipmentPacket` (`:3192-3193`), MAINHAND slot id 0
/// (`EquipmentSlot.java:14`).
/// PATH: op player; `/summon minecraft:allay`; `/item replace` 3 emerald in
/// the selected hotbar slot; one main-hand interact; bounded wait for the
/// allay MAINHAND row.
/// EXPECT: the allay MAINHAND becomes emerald x1 (copyWithCount(1), NOT the
/// whole stack) and the player's emerald drops 3 → 2 (consume(1)); before
/// the interact the empty-handed allay pairs with NO equipment row.
/// WHY: `copyWithCount(1)` copies exactly one; `consume(1)` removes exactly
/// one; equipment sync ships every changed slot per tick
/// (`LivingEntity.java:3186`).
/// DETECTS: giving the whole stack, consuming 0 or >1, the allay not
/// holding the item, a spurious equipment row on the empty allay.
/// LIMITS: the `LIKED_PLAYER` brain memory is server-side (no wire surface
/// here); the ALLAY_ITEM_GIVEN sound EXCLUDES the actor and is the SOUND
/// row's contract, not this one.
async fn sc_allay_give_moves_one_item_into_hand(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_GIVE, [8.5, 64.0, 8.5]).await;
    let s = summon(b, &a, "allay", ALLAY_POS, "").await;
    // Precondition: the empty-handed allay pairs with NO equipment row.
    assert!(
        equip_now(&a, s.id, EQUIP_MAINHAND).is_none(),
        "vanilla: a freshly summoned empty-handed allay must have NO MAINHAND \
         equipment row (ServerEntity.sendPairingData ships only non-empty slots, \
         :363-369), got {:?}:\n{}",
        equip_now(&a, s.id, EQUIP_MAINHAND),
        fmt_events(&a.st().events)
    );
    inventory(b, &a, OP_GIVE, &[(0, "emerald", 3)]).await;
    assert_eq!(
        slot(&a, 36).count,
        3,
        "setup: 3 emerald in the selected slot"
    );
    let m = a.mark();
    poke(b, &a, s.id).await;
    let ev = await_event(b, &a, m, 6, "the allay MAINHAND equipment row", |ev| {
        equip_slot(ev, s.id, EQUIP_MAINHAND)
            .map(|st| !stack_is_empty(&st))
            .unwrap_or(false)
    })
    .await;
    let held = equip_slot(&ev, s.id, EQUIP_MAINHAND).expect("equipment row");
    assert_eq!(
        (held.name(), held.count),
        ("emerald", 1),
        "vanilla: the allay MAINHAND must hold copyWithCount(1) = emerald x1 \
         (Allay.java:287,289), got {} x{}:\n{}",
        held.name(),
        held.count,
        fmt_events(&ev)
    );
    steps(b, 3).await;
    assert_eq!(
        slot(&a, 36).count,
        2,
        "vanilla: the interaction consumes exactly ONE emerald \
         (Allay.java:284,483-485 consume(1)), player slot went 3 → 2"
    );
    a.assert_healthy();
}

/// VANILLA: taking an item back from a holding allay (empty main hand)
/// returns the held stack to the player and empties the allay's hand.
/// `Allay.mobInteract` (`Allay.java:294-308`): the
/// `!itemInHand.isEmpty() && hand == MAIN_HAND && interactionItem.isEmpty()`
/// branch does `setItemSlot(MAIN_HAND, EMPTY)` (:295), plays
/// `ALLAY_ITEM_TAKEN` (:296), throws the allay's INVENTORY items (:298-304,
/// empty here), erases `LIKED_PLAYER` (:306) and `player.addItem(itemInHand)`
/// (:307). The emptied hand is wire-visible: the per-tick equipment change
/// path ships the now-EMPTY slot (`LivingEntity.java:3186` adds every
/// changed slot, emptied ones included).
/// PATH: op player; summon; give an emerald first (allay holds 1); clear the
/// player's hand; one empty-main-hand interact; bounded wait for the
/// cleared MAINHAND row.
/// EXPECT: the player's emerald goes 0 → 1 (addItem) and the allay MAINHAND
/// row becomes EMPTY.
/// WHY: `player.addItem` returns the held stack; `setItemSlot(EMPTY)` clears
/// the hand; equipment sync ships the emptied slot (`LivingEntity.java:3186`).
/// DETECTS: the item not returning, the hand not clearing, a wrong count.
/// LIMITS: the allay's SimpleContainer inventory is empty here, so the
/// :298-304 throw loop drops nothing; the LIKED_PLAYER erase is server-side.
async fn sc_allay_take_returns_item_and_empties_hand(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_TAKE, [8.5, 64.0, 8.5]).await;
    let s = summon(b, &a, "allay", ALLAY_POS, "").await;
    // Give first so the allay holds exactly one emerald (player 3 → 2).
    inventory(b, &a, OP_TAKE, &[(0, "emerald", 3)]).await;
    poke(b, &a, s.id).await;
    steps(b, 4).await;
    assert_eq!(
        equip_now(&a, s.id, EQUIP_MAINHAND).map(|st| (st.name(), st.count)),
        Some(("emerald", 1)),
        "setup: the allay must hold emerald x1 before the take"
    );
    // Empty the player's hand (selected slot), keeping the allay loaded.
    inventory(b, &a, OP_TAKE, &[]).await;
    assert_eq!(slot(&a, 36).count, 0, "setup: bare hand");
    let m = a.mark();
    poke(b, &a, s.id).await;
    let ev = await_event(b, &a, m, 6, "the allay MAINHAND clearing", |ev| {
        equip_slot(ev, s.id, EQUIP_MAINHAND)
            .map(|st| stack_is_empty(&st))
            .unwrap_or(false)
    })
    .await;
    steps(b, 3).await;
    assert_eq!(
        slot(&a, 36).count,
        1,
        "vanilla: the held stack returns to the player via addItem \
         (Allay.java:307), player slot went 0 → 1"
    );
    let held = equip_slot(&ev, s.id, EQUIP_MAINHAND);
    assert!(
        held.as_ref().map(|st| stack_is_empty(st)).unwrap_or(true),
        "vanilla: the allay MAINHAND must be EMPTY after the take \
         (Allay.java:295 setItemSlot(EMPTY)), got {:?}:\n{}",
        held,
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: a main-hand interact with an item ALREADY in the allay's hand
/// matches NONE of the three `mobInteract` branches and is a no-op. With
/// `isDancing()` false the duplicate gate fails (`Allay.java:280`); with the
/// allay's hand NON-empty the give gate (`itemInHand.isEmpty()`, :286) fails;
/// with the player's hand NON-empty the take gate (`interactionItem.isEmpty()`,
/// :294) fails — so control reaches `super.mobInteract` (:309-310), which is
/// PASS for a non-food item. No item moves and no hand-off sound plays.
/// PATH: op player; summon; give an emerald (allay holds 1, player 2); keep
/// the emerald in hand; a second interact; bounded settle; re-read both
/// inventories.
/// EXPECT: the player keeps 2 emerald (no consume) and the allay keeps
/// emerald x1 (no change) — the busy/busy hand-off is rejected by the branch
/// gates.
/// WHY: all three gates are conjunctive and each is violated here; the
/// fall-through `super.mobInteract` does nothing for emerald.
/// DETECTS: a give that ignores the occupied hand, a take that fires with a
/// non-empty player hand, duplicate firing without dance.
/// LIMITS: only the emerald (non-food) fall-through; the duplicate branch
/// needs `isDancing()` (the dance row's setup).
async fn sc_allay_busy_hand_is_noop(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_NEG, [8.5, 64.0, 8.5]).await;
    let s = summon(b, &a, "allay", ALLAY_POS, "").await;
    inventory(b, &a, OP_NEG, &[(0, "emerald", 3)]).await;
    poke(b, &a, s.id).await; // give: allay holds 1, player 3 → 2
    steps(b, 4).await;
    assert_eq!(
        equip_now(&a, s.id, EQUIP_MAINHAND).map(|st| st.count),
        Some(1),
        "setup: the allay holds emerald x1 before the busy-hand interact"
    );
    assert_eq!(slot(&a, 36).count, 2, "setup: the player keeps 2 emerald");
    let m = a.mark();
    poke(b, &a, s.id).await; // allay holds + player holds → no branch matches
    steps(b, 6).await;
    let ev = a.events_since(m);
    assert_eq!(
        slot(&a, 36).count,
        2,
        "vanilla: with the allay's hand occupied AND the player's hand \
         occupied, no branch of Allay.mobInteract matches (:280,286,294 all \
         fail) → super.mobInteract PASS (:309-310): the player must NOT lose \
         an emerald, got {}:\n{}",
        slot(&a, 36).count,
        fmt_events(&ev)
    );
    // The no-op ships NO new equipment row (nothing changed), so the held
    // state must be read from the full history, not the since-mark window.
    assert_eq!(
        equip_now(&a, s.id, EQUIP_MAINHAND).map(|st| st.count),
        Some(1),
        "vanilla: the allay must still hold exactly emerald x1 (no give, no \
         take, Allay.java:286,294 gates), got {:?}:\n{}",
        equip_now(&a, s.id, EQUIP_MAINHAND),
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: the hand-off sound is played with the ACTOR EXCLUDED. Every
/// allay interaction sound uses `level().playSound(player, (Entity) this,
/// sound, NEUTRAL, 2.0F, 1.0F)` (`Allay.java:291` for ALLAY_ITEM_GIVEN). The
/// first argument is the excluded player: `Level.playSound(except,
/// sourceEntity, …)` (`Level.java:388-390`) → `ServerLevel.playSeededSound`
/// (`ServerLevel.java:1131-1141`) → `PlayerList.broadcast(except, …)`, which
/// skips `player == except`. So the interacting operator does NOT hear
/// `entity.allay.item_given`; a second player within
/// `sound.getRange(2.0)` does, at the call-site literals volume 2.0 /
/// pitch 1.0.
/// PATH: two op players (actor + observer 2 blocks from the allay); summon;
/// give the actor 3 emerald; one interact; bounded settle; read both clients.
/// EXPECT: EXACTLY ONE `entity.allay.item_given` at 2.0/1.0 on the observer
/// and NONE on the actor.
/// WHY: `broadcast` excludes the actor and range-checks every other player;
/// the volume/pitch are the `playSound` call-site literals (:291).
/// DETECTS: the sound missing entirely, a wrong volume/pitch, the actor
/// wrongly receiving it (exclusion inverted).
/// LIMITS: only the ALLAY_ITEM_GIVEN row; the take/chime sounds share the
/// same exclusion path (`Allay.java:283,296`).
async fn sc_allay_give_sound_excludes_actor(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_SND_ACTOR, [8.5, 64.0, 8.5]).await;
    let obs = op_player(b, OP_SND_OBS, OBS_POS).await;
    let s = summon(b, &a, "allay", ALLAY_POS, "").await;
    inventory(b, &a, OP_SND_ACTOR, &[(0, "emerald", 3)]).await;
    let ma = a.mark();
    let mo = obs.mark();
    poke(b, &a, s.id).await;
    steps(b, 5).await;
    let eo = obs.events_since(mo);
    assert_one_sound_exact(
        &eo,
        "entity.allay.item_given",
        2.0,
        1.0,
        "the giving allay (observer hears it, Allay.java:291)",
    );
    let ea = a.events_since(ma);
    assert!(
        sound_reports(&ea, "entity.allay.item_given").is_empty(),
        "vanilla: the interacting ACTOR is the `except` player and must NOT \
         hear ALLAY_ITEM_GIVEN (Level.java:388 → PlayerList.broadcast skips \
         except), got {:?}:\n{}",
        sound_reports(&ea, "entity.allay.item_given"),
        fmt_events(&ea)
    );
    a.assert_healthy();
    obs.assert_healthy();
}

/// VANILLA: a jukebox disc insert makes a nearby allay dance — DATA_DANCING
/// (index 16) flips true on the wire, and an eject flips it back false.
/// INSERT: `JukeboxBlock.useItemOn:67-76` (no HAS_RECORD) →
/// `JukeboxPlayable.tryInsertIntoJukebox:37-65` (consumeAndReturn(1)) →
/// `JukeboxBlockEntity.setTheItem:121-133` → `JukeboxSongPlayer.play`
/// (ticksSinceSongStarted=0) → `JukeboxSongPlayer.tick:66-79` emits
/// `GameEvent.JUKEBOX_PLAY` at the block pos when `ticksSinceSongStarted %
/// 20 == 0` (`:81-83` — first at 0, i.e. the jukebox's NEXT block-entity
/// tick), notificationRadius 10 (`GameEvent.java:48`). `Allay.JukeboxListener`
/// (radius 10, `Allay.java:109,597-607`) → `setJukeboxPlaying(pos, true)`
/// (`:314-325`) → `setDancing(true)` (`:380-384`) → `entityData.set`
/// DATA_DANCING = index **16** BOOLEAN (Entity 0-7 `Entity.java:257-271` +
/// LivingEntity 8-14 `LivingEntity.java:326-332` + Mob 15 `Mob.java:103` +
/// PathfinderMob defines none + `Allay.java:83,139`). EJECT: empty-main-hand
/// `use_item_on` → HAS_RECORD → `TRY_WITH_EMPTY_HAND` (`:68-69`) →
/// `ServerPlayerGameMode:432-437` → `useWithoutItem` (`JukeboxBlock:52-64`)
/// → `popOutTheItem:51-67` → `setTheItem(EMPTY)` → `JukeboxSongPlayer.stop
/// :56-64` → JUKEBOX_STOP_PLAY → `setJukeboxPlaying(pos, false)` (`:320-323`
/// jukeboxPos match) → setDancing(false).
/// PATH: op player; summon allay; `/setblock` jukebox; disc ×1 in the
/// selected slot; `use_item_on` the jukebox; bounded wait for the index-16
/// rows; clear the hand; `use_item_on` again to eject; bounded wait.
/// EXPECT: the fresh allay pairs with NO index-16 row (default false
/// omitted); within the window the index-16 row reads Bool(true); after the
/// eject a Bool(false) row follows (false CHANGES from true, so it syncs).
/// WHY: the 20-tick song-player cadence and the tracking-send phase make
/// the exact tick unpinnable (insert lands between ticks; block-entity tick
/// and entity-tracking order vary) — the value rows are exact, the timing
/// is bounded honestly.
/// DETECTS: the dance never starting (listener/radius/setDancing broken), a
/// wrong index, the eject not stopping the dance, a default-false pairing
/// row leaking.
/// LIMITS: only the start/stop flag rows; the dancing-animation ticks and
/// `isSpinning` are client-side (`Allay.tick:233-247` — no unz client
/// package); the panic-stop path (`aiStep:214-217`) needs damage.
async fn sc_allay_jukebox_dance_flag(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_DANCE, [8.5, 64.0, 8.5]).await;
    let s = summon(b, &a, "allay", ALLAY_POS, "").await;
    // Precondition: the fresh allay pairs with NO index-16 row (default
    // false is omitted — ServerEntity non-default-only pairing).
    assert!(
        dancing_now(&a, s.id).is_none(),
        "vanilla: a freshly summoned allay must have NO index-{IDX_DANCING} \
         row (default false omitted), got {:?}:\n{}",
        dancing_now(&a, s.id),
        fmt_events(&a.st().events)
    );
    b.set_block(JUKEBOX_BLOCK, "jukebox", &[]).await;
    b.quiet().await;
    inventory(b, &a, OP_DANCE, &[(0, "music_disc_13", 1)]).await;
    let m = a.mark();
    a.send(out::use_item_on(
        0,
        JUKEBOX_BLOCK,
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    let _ev = await_event(
        b,
        &a,
        m,
        20,
        "the index-16 dancing=true row after the disc insert",
        |ev| last_dancing(ev, s.id) == Some(true),
    )
    .await;
    // Eject: empty main hand → TryEmptyHandInteraction → useWithoutItem →
    // popOutTheItem → JUKEBOX_STOP_PLAY → setDancing(false).
    inventory(b, &a, OP_DANCE, &[]).await;
    let m2 = a.mark();
    a.send(out::use_item_on(
        0,
        JUKEBOX_BLOCK,
        1,
        [0.5, 1.0, 0.5],
        false,
        2,
    ));
    let _ev2 = await_event(
        b,
        &a,
        m2,
        20,
        "the index-16 dancing=false row after the eject",
        |ev| last_dancing(ev, s.id) == Some(false),
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: a dancing allay holding no item, interacted with an
/// amethyst_shard (the DUPLICATES_ALLAYS tag —
/// `unz/data/minecraft/tags/item/duplicates_allays.json`), duplicates while
/// `canDuplicate()`. `Allay.mobInteract:280-285`:
/// `duplicateAllay()` (`:462-473` — EntityTypes.ALLAY.create BREEDING,
/// snapTo position, setPersistenceRequired, resetDuplicationCooldown on BOTH,
/// addFreshEntity) + `broadcastEntityEvent(this, 18)` (→
/// `ServerLevel:1263-1265` sendToTrackingPlayersAndSelf — the ACTOR receives
/// code 18; the hearts are client-side `handleEntityEvent:493-502`) +
/// `playSound(player, this, block.amethyst_block.chime, NEUTRAL, 2.0F,
/// 1.0F)` (`:283` — the actor is the EXCLUDED player) + consume(1)
/// (`:284,483-485`). The cooldown: `resetDuplicationCooldown:475-477` →
/// `setDuplicationCooldown(6000)` (`DUPLICATION_COOLDOWN_TICKS=6000`,
/// `:80`) → DATA_CAN_DUPLICATE (index **17**) = false on BOTH allays
/// (`:457-460`); the per-tick decrement (`:450-455` via aiStep `:219`) only
/// flips the boolean at 0 — 6000 ticks, outside any test window. ORDERING
/// NEGATIVE: a second duplicate-attempt during cooldown fails the
/// `canDuplicate()` gate and falls to the GIVE branch (`:286`) — the allay
/// RECEIVES the shard instead of duplicating.
/// PATH: two op players (actor + chime observer); summon; jukebox dance
/// (the D1 setup); amethyst ×2; one main-hand interact; bounded waits;
/// cooldown window; second interact.
/// EXPECT: a SECOND allay AddEntity (snapTo the original); EntityEvent 18
/// on the original; EXACTLY ONE `block.amethyst_block.chime` at 2.0/1.0 on
/// the observer and NONE on the actor; the player's amethyst 2 → 1;
/// index-17 reads false on BOTH allays and stays false through the bounded
/// window (< 6000); the second interact adds NO allay and NO event 18 but
/// gives the shard to the original (equipment amethyst ×1, player 1 → 0).
/// WHY: the duplicate branch is the ONLY path that spawns an allay and the
/// ONLY consumer of event 18 + the chime; `canDuplicate` is JUST the
/// index-17 boolean (`:479-481` — no population/baby cap in the gate; the
/// `EntityType.create` null-check `:465` is a world spawn cap, unreachable
/// with two allays — excluded source-backed).
/// DETECTS: duplication without dance/amethyst, a missing twin, the event
/// or chime missing or wrongly routed to the actor, the cooldown never
/// setting (a second duplicate firing), the give/take gates firing on the
/// amethyst row.
/// LIMITS: the cooldown's EXPIRY (6000 ticks) is out of window — only the
/// bounded negative (no re-enable) is asserted; the twin's persistence /
/// BREEDING spawn reason are server-side NBT (no wire surface here).
async fn sc_allay_duplicate_on_amethyst(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_DUP, [8.5, 64.0, 8.5]).await;
    let obs = op_player(b, OP_DUP_OBS, OBS_POS).await;
    let allay_kind = vanilla::entity_type("allay");
    let s = summon(b, &a, "allay", ALLAY_POS, "").await;
    // Precondition: the fresh allay pairs with NO index-17 row (default true
    // is omitted).
    assert!(
        can_duplicate_now(&a, s.id).is_none(),
        "vanilla: a freshly summoned allay must have NO index-{IDX_CAN_DUPLICATE} \
         row (default true omitted), got {:?}:\n{}",
        can_duplicate_now(&a, s.id),
        fmt_events(&a.st().events)
    );
    // Dance setup (the duplicate gate requires isDancing()).
    b.set_block(JUKEBOX_BLOCK, "jukebox", &[]).await;
    b.quiet().await;
    inventory(b, &a, OP_DUP, &[(0, "music_disc_13", 1)]).await;
    let m0 = a.mark();
    a.send(out::use_item_on(
        0,
        JUKEBOX_BLOCK,
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    let _ = await_event(b, &a, m0, 20, "the dance before the duplicate", |ev| {
        last_dancing(ev, s.id) == Some(true)
    })
    .await;
    // Amethyst ×2 in the selected slot; one main-hand interact.
    inventory(b, &a, OP_DUP, &[(0, "amethyst_shard", 2)]).await;
    let md = a.mark();
    let mo = obs.mark();
    poke(b, &a, s.id).await;
    let ev = await_event(b, &a, md, 6, "the duplicated allay AddEntity", |ev| {
        // The ORIGINAL was summoned before `md`, so only the TWIN's
        // AddEntity row arrives in this window.
        added(ev, allay_kind)
            .iter()
            .any(|(_, id, _, _)| *id != s.id)
    })
    .await;
    let new_id = added(&ev, allay_kind)
        .iter()
        .map(|(_, id, _, _)| *id)
        .find(|id| *id != s.id)
        .expect("the duplicate AddEntity");
    assert!(
        has_event(&ev, s.id, 18),
        "vanilla: the duplicating allay must broadcast EntityEvent 18 \
         (Allay.java:282 → ServerLevel:1263-1265 tracking+self):\n{}",
        fmt_events(&ev)
    );
    let eo = obs.events_since(mo);
    assert_one_sound_exact(
        &eo,
        "block.amethyst_block.chime",
        2.0,
        1.0,
        "the duplicating allay (observer hears it, Allay.java:283)",
    );
    let ea = a.events_since(md);
    assert!(
        sound_reports(&ea, "block.amethyst_block.chime").is_empty(),
        "vanilla: the interacting ACTOR is the `except` player and must NOT \
         hear the chime (Level.java:388 → PlayerList.broadcast skips except), \
         got {:?}:\n{}",
        sound_reports(&ea, "block.amethyst_block.chime"),
        fmt_events(&ea)
    );
    steps(b, 3).await;
    assert_eq!(
        slot(&a, 36).count,
        1,
        "vanilla: the duplicate consumes exactly ONE amethyst_shard \
         (Allay.java:284,483-485 consume(1)), player slot went 2 → 1"
    );
    assert_eq!(
        can_duplicate_now(&a, s.id),
        Some(false),
        "vanilla: the ORIGINAL must read DATA_CAN_DUPLICATE=false after \
         duplicating (Allay.java:469,475-477,6000t)"
    );
    assert_eq!(
        can_duplicate_now(&a, new_id),
        Some(false),
        "vanilla: the TWIN must read DATA_CAN_DUPLICATE=false (its pairing \
         bundle carries the reset, Allay.java:468)"
    );
    // Bounded cooldown window: the index-17 boolean only flips at 0 after
    // 6000 per-tick decrements (Allay.java:450-455,80) — far outside any
    // window, so every index-17 row in it must stay false.
    steps(b, 20).await;
    let ev_cd = a.events_since(md);
    let cd_rows: Vec<(u64, MetaValue)> = meta_reports(&ev_cd, s.id, IDX_CAN_DUPLICATE)
        .into_iter()
        .chain(meta_reports(&ev_cd, new_id, IDX_CAN_DUPLICATE))
        .collect();
    assert!(
        !cd_rows.is_empty()
            && cd_rows
                .iter()
                .all(|(_, v)| matches!(v, MetaValue::Bool(false))),
        "vanilla: every index-{IDX_CAN_DUPLICATE} row within the bounded \
         window must be false (the 6000-tick cooldown cannot expire here), \
         got {cd_rows:?}:\n{}",
        fmt_events(&ev_cd)
    );
    // ORDERING NEGATIVE: a second duplicate-attempt during cooldown fails
    // the canDuplicate() gate and falls to the GIVE branch (:286).
    let mg = a.mark();
    poke(b, &a, s.id).await;
    let evg = await_event(
        b,
        &a,
        mg,
        6,
        "the cooldown give (no second duplicate)",
        |ev| {
            equip_slot(ev, s.id, EQUIP_MAINHAND)
                .map(|st| !stack_is_empty(&st))
                .unwrap_or(false)
        },
    )
    .await;
    assert_eq!(
        added(&evg, allay_kind).len(),
        0,
        "vanilla: no second allay may spawn while canDuplicate() is false \
         (Allay.java:280 gate):\n{}",
        fmt_events(&evg)
    );
    assert!(
        !has_event(&evg, s.id, 18),
        "vanilla: no EntityEvent 18 while the cooldown gate refuses \
         (Allay.java:280-282):\n{}",
        fmt_events(&evg)
    );
    assert_eq!(
        equip_slot(&evg, s.id, EQUIP_MAINHAND).map(|st| (st.name(), st.count)),
        Some(("amethyst_shard", 1)),
        "vanilla: the refused duplicate falls to the GIVE branch \
         (Allay.java:286-293): the original must receive the shard"
    );
    steps(b, 3).await;
    assert_eq!(
        slot(&a, 36).count,
        0,
        "vanilla: the give consumes the last amethyst (Allay.java:284)"
    );
    a.assert_healthy();
    obs.assert_healthy();
}

dual! {
    allay_give_moves_one_item_into_hand / stock_allay_give_moves_one_item_into_hand => sc_allay_give_moves_one_item_into_hand();
    allay_take_returns_item_and_empties_hand / stock_allay_take_returns_item_and_empties_hand => sc_allay_take_returns_item_and_empties_hand();
    allay_busy_hand_is_noop / stock_allay_busy_hand_is_noop => sc_allay_busy_hand_is_noop();
    allay_give_sound_excludes_actor / stock_allay_give_sound_excludes_actor => sc_allay_give_sound_excludes_actor();
    allay_jukebox_dance_flag / stock_allay_jukebox_dance_flag => sc_allay_jukebox_dance_flag();
    allay_duplicate_on_amethyst / stock_allay_duplicate_on_amethyst => sc_allay_duplicate_on_amethyst();
}
