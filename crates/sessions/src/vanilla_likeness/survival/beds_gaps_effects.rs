//! Beds gap slice: `SleepStatus` float/ceil arithmetic at several
//! `players_sleeping_percentage` values, the join/leave recompute hooks,
//! the per-tick daylight wake recheck, die-while-sleeping, and the
//! `SLEPT_IN_BED` advancement.
//!
//! STATUS: newly authored, Awaiting validation. SmolMC-only witnesses:
//! the stock harness has no bed/sleep/vitals fixtures for this slice, so
//! no stock witness is provided (AGENT_DEBRIEF §8, per-row LIMITS).

use super::*;

const BED_FOOT: [i32; 3] = [2, 64, 0];
const BED_HEAD: [i32; 3] = [2, 64, -1];

/// Private copy of the `beds.rs` fixture (that helper is private there):
/// give Alice a bed, face north so the foot is at `[2,64,0]` and the head
/// at `[2,64,-1]`, place it and wait for the block state.
async fn place_bed(s: &Server, a: &Client) {
    s.fixture_inventory(a, &[(36, "white_bed", 1)]).await;
    // Look north (yaw 180) so BedBlock faces north: foot at [2,64,0], head at [2,64,-1].
    a.send_all(vec![
        out::move_pos_rot([0.5, 64.0, 0.5], 180.0, 0.0, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    a.send(out::use_item_on(
        0,
        [2, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    s.settle().await;
    s.until(a, 8, "white_bed placed", |st| {
        st.block(BED_FOOT)
            .is_some_and(|id| vanilla::describe_state(id).starts_with("white_bed["))
    })
    .await;
}

/// Server plus three joined players (Alice, Bob, Carol), after two
/// settling ticks.
async fn setup_three() -> (Server, Client, Client, Client) {
    let s = start().await;
    let a = s.join("Alice").await;
    let b = s.join("Bob").await;
    let c = s.join("Carol").await;
    s.tick(2).await;
    (s, a, b, c)
}

/// Overlay (SystemChat `overlay: true`) plain texts as received.
fn overlays(ev: &[Event]) -> Vec<String> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat {
                text,
                overlay: true,
            } => Some(text.plain()),
            _ => None,
        })
        .collect()
}

/// Advancement announcement plain texts (`overlay: false`, key prefix
/// `chat.type.advancement.`) as received.
fn advancement_chats(ev: &[Event]) -> Vec<String> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat {
                text,
                overlay: false,
            } => {
                let p = text.plain();
                p.starts_with("chat.type.advancement.").then_some(p)
            }
            _ => None,
        })
        .collect()
}

/// First clock entry of every SetTime as received.
fn clock_ticks(ev: &[Event]) -> Vec<i64> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::SetTime { clocks, .. } if !clocks.is_empty() => Some(clocks[0].1),
            _ => None,
        })
        .collect()
}

/// True when a SetTime jumped to the morning marker (`t % 24000 < 1000`,
/// the `ServerLevel.tick` WAKE_UP_FROM_SLEEP range used by `beds.rs`).
fn has_morning_skip(ev: &[Event]) -> bool {
    clock_ticks(ev).iter().any(|t| (*t % 24_000) < 1_000)
}

/// VANILLA: `server/players/SleepStatus.java` `sleepersNeeded` (26-28):
/// `max(1, Mth.ceil((float)(activePlayers * pct) / 100.0F))`; with 3 active
/// players and pct 33 that is `max(1, ceil(99.0F/100.0F)) = max(1, 1) = 1`
/// (`Mth.ceil(float)` at `util/Mth.java:84-86` is `(int)Math.ceil((double)v)`).
/// `ServerLevel.announceSleepStatus` (667-688) then takes the
/// `areEnoughSleeping` branch (1 sleeping >= 1 needed) and announces
/// `sleep.skipping_night` — NOT `sleep.players_sleeping[1,1]` — because the
/// needed count is already met. `ServerLevel.tick` (350-363) still cannot
/// skip until `areEnoughDeepSleeping` (`Player.isSleepingLongEnough`:
/// `sleepCounter >= 100`, `Player.java:1323-1325`).
/// PATH: operator Alice sets the rule via `/gamerule` (wire-gated by
/// `commands.gamerule.set[players_sleeping_percentage,33]`), night at
/// `fixture_time(13000)`, Alice clicks her bed → `bed_use` →
/// `updateSleepingPlayerList` → overlay to all three members.
/// EXPECT: each of Alice, Bob and Carol receives exactly one overlay
/// `sleep.skipping_night` (the float computation landing on needed = 1),
/// and no morning SetTime (`t % 24000 < 1000`) within 22 ticks (the
/// 100-tick deep-sleep counter has not been reached).
/// WHY: 3 * 33 = 99 (int), (float) 99 / 100.0F = 0.99F, ceil = 1, max(1,1)
/// = 1; 1 sleeper >= 1 needed, so the message is the skipping variant.
/// DETECTS: floor-instead-of-ceil (would give needed 0 → floor 1 here too,
/// but wrong at pct 50/67), float truncation, an announcement withheld
/// from non-sleepers, and a skip before the 100-tick counter.
/// LIMITS: SmolMC-only (no stock sleep fixture; AGENT_DEBRIEF §8); the
/// `sleepCounter >= 100` skip itself is covered by `beds.rs`.
#[tokio::test(start_paused = true)]
async fn sleepers_needed_pct33_three_players_one_sleeper_announces_skipping_night() {
    let (s, a, b, c) = setup_three().await;
    s.grant_operator(&a).await;
    s.command_feedback(
        &a,
        "gamerule players_sleeping_percentage 33",
        "commands.gamerule.set[players_sleeping_percentage,33]",
        5,
    )
    .await;
    s.fixture_time(13_000, false).await;
    place_bed(&s, &a).await;

    let (ma, mb, mc) = (a.mark(), b.mark(), c.mark());
    a.send(out::use_item_on(
        0,
        BED_FOOT,
        1,
        [0.5, 0.5625, 0.5],
        false,
        2,
    ));
    s.settle().await;
    s.tick(20).await;

    // Positive evidence the sleep registered: observer sees Pose.SLEEPING.
    let poses = meta(&b.events_since(mb), a.entity(), 6);
    assert!(
        poses
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Pose(2))),
        "PRECONDITION Alice asleep (pose 2) at pct 33:\n{}",
        ctx(&b.events_since(mb))
    );
    for (name, cl, m) in [("Alice", &a, ma), ("Bob", &b, mb), ("Carol", &c, mc)] {
        let ev = cl.events_since(m);
        assert_eq!(
            overlays(&ev),
            vec!["sleep.skipping_night".to_owned()],
            "{name} overlay at pct 33 (needed = max(1, ceil(0.99)) = 1, \
             one sleeper meets it → skipping_night, not players_sleeping[1,1])"
        );
        assert!(
            !has_morning_skip(&ev),
            "{name}: no morning skip before the 100-tick deep-sleep counter at pct 33"
        );
    }
    a.assert_healthy();
    b.assert_healthy();
    c.assert_healthy();
}

/// VANILLA: `SleepStatus.sleepersNeeded` (`SleepStatus.java:26-28`) with 3
/// active players and pct 50: `max(1, ceil((float)(3 * 50) / 100.0F)) =
/// max(1, ceil(1.5F)) = 2`. One sleeper does not meet 2, so
/// `announceSleepStatus` (`ServerLevel.java:667-688`) announces
/// `sleep.players_sleeping` with args `(amountSleeping, sleepersNeeded)` =
/// `(1, 2)`, and `ServerLevel.tick` (350-363) cannot skip.
/// PATH: as the pct-33 row, with pct 50.
/// EXPECT: each of the three players receives exactly one overlay
/// `sleep.players_sleeping[1,2]` (harness `Text::plain` renders the int
/// args verbatim), and no morning SetTime within 22 ticks.
/// WHY: (float)(3*50)/100.0F = 1.5F exactly; ceil(1.5) = 2; 1 < 2.
/// DETECTS: ceil replaced by floor/round (would give 1 or 2 → wrong needed),
/// the args swapped in the translation, an early skip.
/// LIMITS: SmolMC-only (no stock sleep fixture; AGENT_DEBRIEF §8).
#[tokio::test(start_paused = true)]
async fn sleepers_needed_pct50_three_players_one_sleeper_shows_one_of_two() {
    let (s, a, b, c) = setup_three().await;
    s.grant_operator(&a).await;
    s.command_feedback(
        &a,
        "gamerule players_sleeping_percentage 50",
        "commands.gamerule.set[players_sleeping_percentage,50]",
        5,
    )
    .await;
    s.fixture_time(13_000, false).await;
    place_bed(&s, &a).await;

    let (ma, mb, mc) = (a.mark(), b.mark(), c.mark());
    a.send(out::use_item_on(
        0,
        BED_FOOT,
        1,
        [0.5, 0.5625, 0.5],
        false,
        2,
    ));
    s.settle().await;
    s.tick(20).await;

    let poses = meta(&b.events_since(mb), a.entity(), 6);
    assert!(
        poses
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Pose(2))),
        "PRECONDITION Alice asleep (pose 2) at pct 50:\n{}",
        ctx(&b.events_since(mb))
    );
    for (name, cl, m) in [("Alice", &a, ma), ("Bob", &b, mb), ("Carol", &c, mc)] {
        let ev = cl.events_since(m);
        assert_eq!(
            overlays(&ev),
            vec!["sleep.players_sleeping[1,2]".to_owned()],
            "{name} overlay at pct 50 (needed = ceil(1.5) = 2, one sleeper short)"
        );
        assert!(
            !has_morning_skip(&ev),
            "{name}: no morning skip while sleepers are short at pct 50"
        );
    }
    a.assert_healthy();
    b.assert_healthy();
    c.assert_healthy();
}

/// VANILLA: `SleepStatus.sleepersNeeded` (`SleepStatus.java:26-28`) with 3
/// active players and pct 67: `max(1, ceil((float)(3 * 67) / 100.0F)) =
/// max(1, ceil(2.01F)) = 3`. One sleeper does not meet 3 →
/// `sleep.players_sleeping[1,3]` to everyone, no skip.
/// PATH: as the pct-33 row, with pct 67.
/// EXPECT: each of the three players receives exactly one overlay
/// `sleep.players_sleeping[1,3]`, and no morning SetTime within 22 ticks.
/// WHY: (float)(3*67)/100.0F = 2.01F; ceil = 3; 1 < 3.
/// DETECTS: ceil replaced by round/floor (2.01 would round to 2), wrong
/// active-player count, an early skip.
/// LIMITS: SmolMC-only (no stock sleep fixture; AGENT_DEBRIEF §8).
#[tokio::test(start_paused = true)]
async fn sleepers_needed_pct67_three_players_one_sleeper_shows_one_of_three() {
    let (s, a, b, c) = setup_three().await;
    s.grant_operator(&a).await;
    s.command_feedback(
        &a,
        "gamerule players_sleeping_percentage 67",
        "commands.gamerule.set[players_sleeping_percentage,67]",
        5,
    )
    .await;
    s.fixture_time(13_000, false).await;
    place_bed(&s, &a).await;

    let (ma, mb, mc) = (a.mark(), b.mark(), c.mark());
    a.send(out::use_item_on(
        0,
        BED_FOOT,
        1,
        [0.5, 0.5625, 0.5],
        false,
        2,
    ));
    s.settle().await;
    s.tick(20).await;

    let poses = meta(&b.events_since(mb), a.entity(), 6);
    assert!(
        poses
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Pose(2))),
        "PRECONDITION Alice asleep (pose 2) at pct 67:\n{}",
        ctx(&b.events_since(mb))
    );
    for (name, cl, m) in [("Alice", &a, ma), ("Bob", &b, mb), ("Carol", &c, mc)] {
        let ev = cl.events_since(m);
        assert_eq!(
            overlays(&ev),
            vec!["sleep.players_sleeping[1,3]".to_owned()],
            "{name} overlay at pct 67 (needed = ceil(2.01) = 3, two sleepers short)"
        );
        assert!(
            !has_morning_skip(&ev),
            "{name}: no morning skip while sleepers are short at pct 67"
        );
    }
    a.assert_healthy();
    b.assert_healthy();
    c.assert_healthy();
}

/// VANILLA: `SleepStatus.sleepersNeeded` (`SleepStatus.java:26-28`) floors
/// at 1: `max(1, ceil(0 * pct / 100.0F))`. Without the floor,
/// `areEnoughSleeping(0)` (16-18) is `0 >= 0` = true for ZERO sleepers and
/// `ServerLevel.tick` (350-363) would skip night every tick. Phase 1
/// therefore requires NO announcement (vanilla `SleepStatus.update`
/// (38-58) cannot announce while nobody slept before or now) and NO
/// morning SetTime. Phase 2 proves the mechanism is alive and the floor
/// holds for sleepers too: one sleeper at pct 0 meets needed = 1 →
/// `sleep.skipping_night` at the click and a morning skip once the
/// 100-tick deep-sleep counter is reached.
/// PATH: operator sets pct 0 (wire-gated), night at `fixture_time(13000)`,
/// 30 idle ticks, then Alice places a bed and sleeps.
/// EXPECT: phase 1: no `sleep.skipping_night` overlay and no SetTime with
/// `t % 24000 < 1000`; phase 2: exactly one `sleep.skipping_night` overlay
/// for Alice and a morning SetTime by 112 ticks after the click.
/// WHY: `ceil(0) = 0` but `max(1, 0) = 1`, so 0 sleepers never satisfy
/// `areEnoughSleeping(0)`; 1 sleeper does.
/// DETECTS: a missing `max(1, …)` floor (constant night skip with zero
/// sleepers), a skip that ignores the deep-sleep counter, a dead clock.
/// LIMITS: SmolMC-only (no stock sleep fixture; AGENT_DEBRIEF §8); the
/// phase-1 negative is backed by the phase-2 positive on the same server.
#[tokio::test(start_paused = true)]
async fn pct_zero_without_sleepers_never_skips_night() {
    let (s, a) = setup().await;
    s.grant_operator(&a).await;
    s.command_feedback(
        &a,
        "gamerule players_sleeping_percentage 0",
        "commands.gamerule.set[players_sleeping_percentage,0]",
        5,
    )
    .await;
    s.fixture_time(13_000, false).await;

    // Phase 1: night runs with zero sleepers; nothing may announce or skip.
    let m1 = a.mark();
    s.tick(30).await;
    let ev1 = a.events_since(m1);
    assert!(
        !overlays(&ev1)
            .iter()
            .any(|k| k.starts_with("sleep.")),
        "no sleep announcement with zero sleepers at pct 0 (SleepStatus.update \
         cannot announce):\n{}",
        ctx(&ev1)
    );
    assert!(
        !has_morning_skip(&ev1),
        "zero sleepers at pct 0 must NOT skip night (sleepersNeeded(0) must \
         floor at 1, else areEnoughSleeping(0) is trivially true)"
    );

    // Phase 2: one sleeper meets the floored needed count and skips.
    place_bed(&s, &a).await;
    let m2 = a.mark();
    a.send(out::use_item_on(
        0,
        BED_FOOT,
        1,
        [0.5, 0.5625, 0.5],
        false,
        2,
    ));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(
        overlays(&a.events_since(m2)),
        vec!["sleep.skipping_night".to_owned()],
        "one sleeper at pct 0: needed floors to 1 → skipping_night"
    );
    s.tick(110).await;
    assert!(
        has_morning_skip(&a.events_since(m2)),
        "deep sleep must skip night to morning at pct 0 with one sleeper"
    );
    a.assert_healthy();
}

/// VANILLA: `ServerLevel.java` `ChunkArea.onTrackingStart` (2061-2070):
/// a joining player is added to `this.players` and
/// `updateSleepingPlayerList` runs → `SleepStatus.update` (38-58) recounts
/// (active 1 → 2, sleeping 1) → `announceSleepStatus` (667-688): at the
/// default pct 100, needed = `max(1, ceil(2 * 100 / 100.0F))` = 2, one
/// sleeper is short → `sleep.players_sleeping[1,2]` to every player of
/// the level, the joiner included.
/// PATH: Alice sleeps alone at night (overlay `sleep.skipping_night`,
/// needed 1 met), Bob joins (tracking-start gate: Alice sees Bob's
/// entity), bounded ticks.
/// EXPECT: after Bob's tracking starts, Alice and Bob each receive exactly
/// one overlay `sleep.players_sleeping[1,2]`.
/// WHY: the recount on tracking start is the only path that lowers the
/// announcement from skipping_night to players_sleeping once a second
/// active player exists.
/// DETECTS: no recompute on join (the status keeps the old 1-active
/// counts), a recompute that does not announce, an overlay sent only to
/// the joiner or only to the sleeper.
/// LIMITS: SmolMC-only (no stock sleep fixture; AGENT_DEBRIEF §8); the
/// 100-tick deep-skip interaction is out of scope (window ≪ 101 ticks).
#[tokio::test(start_paused = true)]
async fn join_recomputes_sleep_overlay_to_one_of_two() {
    let (s, a) = setup().await;
    s.fixture_time(13_000, false).await;
    place_bed(&s, &a).await;

    // Alice sleeps alone: needed 1 met → skipping_night to her.
    let ma = a.mark();
    a.send(out::use_item_on(
        0,
        BED_FOOT,
        1,
        [0.5, 0.5625, 0.5],
        false,
        2,
    ));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(
        overlays(&a.events_since(ma)),
        vec!["sleep.skipping_night".to_owned()],
        "PRECONDITION Alice sleeps alone (1 of 1, needed 1)"
    );

    // Bob joins: `onTrackingStart` must recompute the sleep status.
    let b = s.join("Bob").await;
    s.until(&a, 10, "PRECONDITION Bob tracked by Alice", |st| {
        st.entities.contains_key(&b.entity())
    })
    .await;
    let (ma2, mb) = (a.mark(), b.mark());
    s.tick(4).await;

    let ea = a.events_since(ma2);
    assert_eq!(
        overlays(&ea),
        vec!["sleep.players_sleeping[1,2]".to_owned()],
        "Alice after Bob joins (ServerLevel.java:2061-2070 recount): \
         expected players_sleeping[1,2]\n{}",
        ctx(&ea)
    );
    let eb = b.events_since(mb);
    assert_eq!(
        overlays(&eb),
        vec!["sleep.players_sleeping[1,2]".to_owned()],
        "Bob after joining (announceSleepStatus reaches every player)"
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `ServerLevel.java` `ChunkArea.onTrackingEnd` (2102-2108): a
/// leaving player is removed from `this.players` and
/// `updateSleepingPlayerList` runs → `SleepStatus.update` recounts (active
/// 2 → 1, sleeping 1) → counts changed with a sleeper before →
/// `announceSleepStatus`: needed back to `max(1, ceil(1 * 100 / 100.0F))`
/// = 1, one sleeper meets it → `sleep.skipping_night` to the remaining
/// players.
/// PATH: Alice and Bob present; Alice sleeps (needed 2 not met →
/// `sleep.players_sleeping[1,2]` to both, the positive precondition);
/// Bob disconnects; bounded ticks.
/// EXPECT: after Bob's removal, Alice receives exactly one overlay
/// `sleep.skipping_night` and no further sleep overlay.
/// WHY: the leave recompute is what turns the 1-of-2 status back into a
/// met requirement; vanilla removes the player from `players` before the
/// recount, so the leaver is not counted.
/// DETECTS: no recompute on leave (status stuck at 1-of-2), a recount that
/// still counts the leaver, a missing announcement.
/// LIMITS: SmolMC-only (no stock sleep fixture; AGENT_DEBRIEF §8); the
/// leaver's own stream after disconnect is not asserted.
#[tokio::test(start_paused = true)]
async fn leave_recomputes_sleep_status_back_to_skipping_night() {
    let (s, a, b) = setup_two().await;
    s.fixture_time(13_000, false).await;
    place_bed(&s, &a).await;

    let (ma, mb) = (a.mark(), b.mark());
    a.send(out::use_item_on(
        0,
        BED_FOOT,
        1,
        [0.5, 0.5625, 0.5],
        false,
        2,
    ));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(
        overlays(&a.events_since(ma)),
        vec!["sleep.players_sleeping[1,2]".to_owned()],
        "PRECONDITION Alice: 1 of 2 with Bob present"
    );
    assert_eq!(
        overlays(&b.events_since(mb)),
        vec!["sleep.players_sleeping[1,2]".to_owned()],
        "PRECONDITION Bob sees 1 of 2"
    );

    // Bob leaves: `onTrackingEnd` must recompute the sleep status.
    let ma2 = a.mark();
    b.disconnect().await;
    s.tick(4).await;
    let ea = a.events_since(ma2);
    assert_eq!(
        overlays(&ea),
        vec!["sleep.skipping_night".to_owned()],
        "Alice after Bob leaves (ServerLevel.java:2102-2108 recount): \
         needed back to 1 → skipping_night\n{}",
        ctx(&ea)
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/player/Player.java` `tick` (233-248): while
/// sleeping, every tick rechecks the bed's `BedRule.CAN_SLEEP_WHEN_DARK`
/// (`world/attribute/BedRule.java`: `Rule.WHEN_DARK` →
/// `Level.isDarkOutside` (359-361) → `!hasFixedTime && skyDarken >= 4`);
/// when daylight arrives (`fixture_time(1000)`, well inside the sky-light
/// bright window), `stopSleepInBed(false, true)` runs →
/// `ServerPlayer.stopSleepInBed` (1450-1461): `ClientboundAnimatePacket`
/// with `ClientboundAnimatePacket.WAKE_UP = 0`
/// (`network/protocol/game/ClientboundAnimatePacket.java:12`) to
/// `sendToTrackingPlayersAndSelf` (`ChunkMap.java:1400-1407`), the bed
/// head becomes `occupied=false`, the status recomputes to 0 of 2
/// (`sleep.players_sleeping[0,2]`), and the clock is NOT touched (no
/// `ServerLevel.tick` skip: `t % 24000` stays 1000, never 0).
/// PATH: night sleep at 13000 with Bob observing, daylight fixture at
/// ~5 ticks (sleepCounter ≪ 100), bounded ticks.
/// EXPECT: Alice and Bob each receive `Animate(Alice, 0)`; the bed head
/// shows `occupied=false`; both receive exactly one
/// `sleep.players_sleeping[0,2]`; Alice's pose leaves SLEEPING; no SetTime
/// with `t % 24000 == 0`.
/// WHY: the wake is a per-tick server recheck of the bed rule, not a
/// client-side or clock-triggered event; the wake path sends no clock
/// packet.
/// DETECTS: missing per-tick canSleep recheck (sleeper stuck until the
/// 100-tick skip), wake without the animation to trackers, a bed left
/// occupied, a spurious time skip on wake.
/// LIMITS: SmolMC-only (no stock sleep fixture; AGENT_DEBRIEF §8);
/// `skyDarken` derives from the vanilla day timeline (production's own
/// `dark_outside` table flips at 12523/23478; 1000 is bright).
#[tokio::test(start_paused = true)]
async fn daylight_during_sleep_wakes_player_without_time_skip() {
    let (s, a, b) = setup_two().await;
    s.fixture_time(13_000, false).await;
    place_bed(&s, &a).await;

    let mb = b.mark();
    a.send(out::use_item_on(
        0,
        BED_FOOT,
        1,
        [0.5, 0.5625, 0.5],
        false,
        2,
    ));
    s.settle().await;
    s.tick(2).await;

    // PRECONDITION: Alice is asleep and the bed is occupied.
    let poses = meta(&b.events_since(mb), a.entity(), 6);
    assert!(
        poses
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Pose(2))),
        "PRECONDITION Alice asleep before daylight:\n{}",
        ctx(&b.events_since(mb))
    );
    assert!(
        a.st()
            .block(BED_HEAD)
            .is_some_and(|id| vanilla::describe_state(id).contains("occupied=true")),
        "PRECONDITION the bed head is occupied while Alice sleeps"
    );

    // Daylight arrives long before sleepCounter reaches 100.
    s.fixture_time(1_000, false).await;
    let (ma, mb2) = (a.mark(), b.mark());
    s.tick(4).await;

    let me = a.entity();
    let ea = a.events_since(ma);
    let eb = b.events_since(mb2);
    assert!(
        ea.iter()
            .any(|e| matches!(e.pkt, Cb::Animate { id, action: 0 } if id == me)),
        "Alice must wake with Animate(WAKE_UP=0) when daylight breaks \
         (Player.java:233-248 → ServerPlayer.java:1450-1461):\n{}",
        ctx(&ea)
    );
    assert!(
        eb.iter()
            .any(|e| matches!(e.pkt, Cb::Animate { id, action: 0 } if id == me)),
        "Bob (tracker) must see Alice's wake animation \
         (sendToTrackingPlayersAndSelf):\n{}",
        ctx(&eb)
    );
    assert!(
        a.st()
            .block(BED_HEAD)
            .is_some_and(|id| vanilla::describe_state(id).contains("occupied=false")),
        "the light wake must free the bed (occupied=false)"
    );
    assert_eq!(
        overlays(&ea),
        vec!["sleep.players_sleeping[0,2]".to_owned()],
        "Alice: 0 of 2 after the light wake (stopSleepInBed updates the list)"
    );
    assert_eq!(
        overlays(&eb),
        vec!["sleep.players_sleeping[0,2]".to_owned()],
        "Bob: 0 of 2 after the light wake"
    );
    let poses_after = meta(&ea, me, 6);
    assert!(
        poses_after
            .last()
            .is_some_and(|(_, v)| !matches!(v, MetaValue::Pose(2))),
        "Alice's pose must leave SLEEPING after the wake: {poses_after:?}"
    );
    assert!(
        !clock_ticks(&ea).iter().any(|t| (*t % 24_000) == 0),
        "the light wake must not touch the clock (no ≡0 mod 24000 SetTime)"
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `server/commands/KillCommand.java` (no-target form → the
/// source entity) → `world/entity/LivingEntity.java` `kill` (320-322):
/// `hurtServer(level, genericKill, Float.MAX_VALUE)` → `hurtServer`
/// (1262-1264) wakes a sleeping victim (`isSleeping → stopSleeping` →
/// `ServerPlayer.stopSleepInBed` → `Animate(WAKE_UP=0)` to trackers and
/// self) → `die()` (1581+) also rechecks `isSleeping` (1590-1592) →
/// `PlayerList.respawn` builds a fresh, non-sleeping player at the saved
/// bed respawn. The death frees the bed and the status recount (sleeping
/// 1 → 0, active 2, needed 2) announces `sleep.players_sleeping[0,2]` to
/// everyone.
/// PATH: night sleep with Bob present; Alice (operator) runs `/kill Alice`
/// (wire-gated by `commands.kill.success.single[Alice]`); bounded ticks;
/// then Alice sends PERFORM_RESPAWN.
/// EXPECT: Bob sees `Animate(Alice, 0)`; Alice's health reaches 0; the bed
/// head becomes `occupied=false`; Alice and Bob each receive exactly one
/// `sleep.players_sleeping[0,2]`; after PERFORM_RESPAWN Alice teleports
/// near the bed `[2.5, 64, 0.5]`.
/// WHY: `Float.MAX_VALUE` generic-kill damage guarantees death in one
/// hit; the respawn bound mirrors `beds.rs` (respawn finds a stand spot
/// within a few blocks of the bed).
/// DETECTS: damage-time wake missing (corpse still in bed), the bed left
/// occupied, a status recount that keeps the dead sleeper, respawning far
/// from the bed or not at all.
/// LIMITS: SmolMC-only (no stock sleep fixture; AGENT_DEBRIEF §8); the
/// exact respawn offset is bounded, not exact (`beds.rs` precedent);
/// `genericKill` invulnerability tags are not part of this slice.
#[tokio::test(start_paused = true)]
async fn kill_while_sleeping_wakes_respawns_near_bed() {
    let (s, a, b) = setup_two().await;
    s.grant_operator(&a).await;
    s.fixture_time(13_000, false).await;
    place_bed(&s, &a).await;

    let mb = b.mark();
    a.send(out::use_item_on(
        0,
        BED_FOOT,
        1,
        [0.5, 0.5625, 0.5],
        false,
        2,
    ));
    s.settle().await;
    s.tick(2).await;
    let poses = meta(&b.events_since(mb), a.entity(), 6);
    assert!(
        poses
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Pose(2))),
        "PRECONDITION Alice asleep before /kill:\n{}",
        ctx(&b.events_since(mb))
    );

    // The kill itself: gate on the command feedback, then observe.
    let (ma, mb2) = (a.mark(), b.mark());
    s.command_feedback(
        &a,
        "kill Alice",
        "commands.kill.success.single[Alice]",
        5,
    )
    .await;
    s.tick(4).await;

    let me = a.entity();
    let ea = a.events_since(ma);
    let eb = b.events_since(mb2);
    assert!(
        eb.iter()
            .any(|e| matches!(e.pkt, Cb::Animate { id, action: 0 } if id == me)),
        "Bob must see the damage-time wake animation \
         (LivingEntity.hurtServer:1262-1264 → stopSleepInBed):\n{}",
        ctx(&eb)
    );
    assert!(
        healths(&ea).iter().any(|(_, h, _, _)| *h <= 0.0),
        "Alice must die from the generic kill:\n{}",
        ctx(&ea)
    );
    assert!(
        a.st()
            .block(BED_HEAD)
            .is_some_and(|id| vanilla::describe_state(id).contains("occupied=false")),
        "death must free the bed"
    );
    assert_eq!(
        overlays(&ea),
        vec!["sleep.players_sleeping[0,2]".to_owned()],
        "Alice: 0 of 2 after the death wake"
    );
    assert_eq!(
        overlays(&eb),
        vec!["sleep.players_sleeping[0,2]".to_owned()],
        "Bob: 0 of 2 after the death wake"
    );

    // Respawn at the bed.
    let rm = a.mark();
    a.send(out::client_command(0));
    s.until(&a, 15, "respawn teleport", |st| {
        st.events[rm..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. }))
    })
    .await;
    let pos = a.position();
    assert!(
        (pos[0] - 2.5).abs() <= 2.0 && (pos[2] - 0.5).abs() <= 2.5,
        "expected respawn near the bed [2.5, 64, 0.5], got {pos:?}"
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `server/level/ServerPlayer.java` `startSleepInBed` (1399-1403):
/// a successful sleep (with `canSetSpawn`) fires
/// `CriteriaTriggers.SLEPT_IN_BED.trigger(this)`; the advancement
/// `data/minecraft/advancement/adventure/sleep_in_bed.json` has the single
/// criterion `slept_in_bed` and an announced display (title
/// `advancements.adventure.sleep_in_bed.title`).
/// `server/PlayerAdvancements.java` `award` (218-244): on the first
/// completion, if `announceChat` and `show_advancement_messages`,
/// `playerList.broadcastSystemMessage` sends
/// `AdvancementType.TASK.createAnnouncement` (`advancements/AdvancementType.java:51-53`):
/// `chat.type.advancement.task` with `[displayName, decorated name]`; the
/// decorated name wraps the title in square brackets
/// (`Advancement.decorateName`), and the harness `Text::plain` renders it
/// `chat.square_brackets[advancements.adventure.sleep_in_bed.title]`
/// (precedent `combat/edge_advancements_mobvictim.rs`).
/// PATH: night sleep by Alice with Bob present; bounded ticks.
/// EXPECT: Alice and Bob each receive exactly one non-overlay SystemChat
/// `chat.type.advancement.task[Alice,chat.square_brackets[advancements.adventure.sleep_in_bed.title]]`
/// and no other advancement announcement.
/// WHY: the broadcast reaches every player (not just the sleeper) and the
/// criterion can complete only once, so exactly one announcement each.
/// DETECTS: the trigger not wired at all, an announcement only to the
/// sleeper, a wrong frame key (goal/challenge), a missing or doubled
/// broadcast.
/// LIMITS: SmolMC-only (no stock sleep fixture; AGENT_DEBRIEF §8);
/// `show_advancement_messages` default true; advancements do not persist
/// across harness worlds, so "exactly once" is within this run.
#[tokio::test(start_paused = true)]
async fn sleep_triggers_slept_in_bed_advancement() {
    let (s, a, b) = setup_two().await;
    s.fixture_time(13_000, false).await;
    place_bed(&s, &a).await;

    let (ma, mb) = (a.mark(), b.mark());
    a.send(out::use_item_on(
        0,
        BED_FOOT,
        1,
        [0.5, 0.5625, 0.5],
        false,
        2,
    ));
    s.settle().await;
    s.tick(2).await;

    // PRECONDITION: the sleep actually happened (observer pose + bed).
    let poses = meta(&b.events_since(mb), a.entity(), 6);
    assert!(
        poses
            .iter()
            .any(|(_, v)| matches!(v, MetaValue::Pose(2))),
        "PRECONDITION Alice asleep (the trigger's prerequisite):\n{}",
        ctx(&b.events_since(mb))
    );

    const WANT: &str = "chat.type.advancement.task[Alice,chat.square_brackets[advancements.adventure.sleep_in_bed.title]]";
    let ea = advancement_chats(&a.events_since(ma));
    let eb = advancement_chats(&b.events_since(mb));
    assert_eq!(
        ea,
        vec![WANT.to_owned()],
        "Alice's SLEPT_IN_BED announcement (ServerPlayer.java:1399-1403 → \
         PlayerAdvancements.award:218-244)"
    );
    assert_eq!(
        eb,
        vec![WANT.to_owned()],
        "Bob's broadcast copy of the same announcement"
    );
    a.assert_healthy();
    b.assert_healthy();
}
