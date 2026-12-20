//! `edge_tax_happyghast` — HappyGhast rest laws (REMAINDER cluster). Every
//! row is a stock-only witness under the uniform ENT-edge_remn-01 mask
//! (`edge_tax_remn_support::require_remn_surface`). Status: AWAITING
//! VALIDATION.
//!
//! Wire-index inventory, D-ledger (R-D1/R-D2) and exclusion mechanism
//! wording live in `edge_tax_remn_support.rs`. The ghast chain: Entity 0-7 +
//! LivingEntity 8-14 + Mob 15 + AgeableMob 16-17 (Animal/TamableAnimal
//! define NO synched data — grep-clean) → HappyGhast **18** IS_LEASH_HOLDER
//! / **19** STAYS_STILL (`HappyGhast.java:76-77/:489-490`, both BOOLEAN
//! default false). STAYS_STILL=19 is chain-derived → PROBE-GATED (gate-3
//! stock rows are the probe).

use super::edge_breed_support::{set_difficulty, steps};
use super::edge_drops_support::{cmd, dual};
use super::edge_phys_support::GROUND;
use super::edge_tame2_support::{rig, summon_wait_trim};
use super::edge_tax_remn_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, out};

/// The `Cb::EntityPositionSync` rows of entity `id` as ticks.
fn pos_sync_rows(ev: &[crate::vanilla_likeness::harness::Event], id: i32) -> Vec<u64> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityPositionSync { id: d, .. } if *d == id => Some(e.tick),
            _ => None,
        })
        .collect()
}

/// VANILLA: the STAYS_STILL flip law — R-D1 (the scout memo's "mount →
/// STAYS_STILL true" is WRONG). `addPassenger` (`HappyGhast.java:305-319`):
/// the FIRST passenger plays `HARNESS_GOGGLES_DOWN`; then
/// `scanPlayerAboveGhast()` (`:564-582`) — the riding player's ROOT vehicle
/// IS the ghast → `!(rootVehicle instanceof HappyGhast)` false → returns
/// false → `setServerStillTimeout(0)` (`:313`): the 0→0 transition sends NO
/// position sync (`:88-96` gate `serverStillTimeout <= 0 && n > 0`) and
/// `syncStayStillFlag` keeps STAYS_STILL FALSE (`:501-503` — same value,
/// not dirty → NO idx-19 pair). The 0→>0 flip rides the
/// `removePassenger` leg (`:322-333` → `setServerStillTimeout(10)` `:325`):
/// the position-sync packet (`:94-95`, `ClientboundEntityPositionSyncPacket`)
/// + STAYS_STILL true (idx-19 Bool pair); the last passenger leaving plays
/// `HARNESS_GOGGLES_UP` (`:330`). The voluntary dismount driver is the
/// shift flag (R-D2 — `Player.rideTick` `Player.java:436-443`, no extra
/// gate).
/// PATH: `{NoAI:1b}` adult ghast at [10.5,64,10.5]; player at
///   [10.5,64,8.5]; phase 1: `/ride @s mount
///   @e[type=minecraft:happy_ghast,limit=1]` (RideCommand.java:42-62 —
///   `commands.ride.mount.success`); phase 2: `out::player_input(32)`.
/// EXPECT: phase 1 — ≥1 GOGGLES_DOWN, ZERO idx-19 rows, ZERO
///   EntityPositionSync for the ghast (R-D1); phase 2 — ≥1 GOGGLES_UP,
///   ≥1 EntityPositionSync for the ghast, idx-19 pairs exactly
///   [(tk, true)] in-window.
/// WHY: the flip-direction correction is the whole row — a mount-side flip
///   (the memo's law) would fail phase 1.
/// DETECTS: a mount that flips STAYS_STILL, a missing position-sync on the
///   0→10 transition, a missing goggles sound, a wrong idx-19.
/// LIMITS: NoAI pins the ghast (no flight drift); the ghast's tickCount
///   stays ≤ 60 in-window (the drain gate — HG2's subject — never fires).
async fn sc_hg_stays_still_flip(b: &Backend) {
    require_remn_surface(b, "STAYS_STILL flip");
    let c = rig(b, "HgFlip", [10.5, GROUND, 8.5]).await;
    set_difficulty(b, &c, "normal", 2).await;
    let m = c.mark();
    let (_, id, _, _) =
        summon_wait_trim(b, &c, "happy_ghast", [10.5, GROUND, 10.5], "{NoAI:1b}").await;
    steps(b, 2).await;

    // Phase 1: the mount — GOGGLES_DOWN, NO STAYS_STILL flip (R-D1).
    let m1 = c.mark();
    cmd(
        b,
        &c,
        "ride @s mount @e[type=minecraft:happy_ghast,limit=1]",
        "commands.ride.mount.success",
    )
    .await;
    steps(b, 2).await;
    b.quiet().await;
    let ev1 = c.events_since(m1);
    assert!(
        !sounds_named(&ev1, SND_GOGGLES_DOWN).is_empty(),
        "vanilla: the first passenger plays HARNESS_GOGGLES_DOWN \
         (HappyGhast.java:306-308):\n{}",
        fmt_events(&ev1)
    );
    assert!(
        meta_rows(&ev1, id, HG_STAYS_STILL).is_empty(),
        "vanilla: the riding player's scanPlayerAboveGhast is FALSE (root \
         vehicle == ghast — :571-577) → setServerStillTimeout(0) (:313): \
         0→0 sends NO sync and keeps STAYS_STILL false — NO idx-19 pair at \
         MOUNT (R-D1, the memo's mount-flip law is WRONG):\n{}",
        fmt_events(&ev1)
    );
    assert!(
        pos_sync_rows(&ev1, id).is_empty(),
        "vanilla: the 0→0 transition sends NO position sync (:88-96 gate):\n{}",
        fmt_events(&ev1)
    );

    // Phase 2: the shift dismount — the 0→10 flip rides THIS leg.
    let m2 = c.mark();
    c.send(out::player_input(32));
    steps(b, 2).await;
    b.quiet().await;
    let ev2 = c.events_since(m2);
    assert!(
        !sounds_named(&ev2, SND_GOGGLES_UP).is_empty(),
        "vanilla: the last passenger leaving plays HARNESS_GOGGLES_UP \
         (HappyGhast.java:329-331):\n{}",
        fmt_events(&ev2)
    );
    let sync = pos_sync_rows(&ev2, id);
    assert!(
        !sync.is_empty(),
        "vanilla: the 0→10 transition sends the position-sync packet \
         (:88-96 — ClientboundEntityPositionSyncPacket):\n{}",
        fmt_events(&ev2)
    );
    let stays = bool_rows(&ev2, id, HG_STAYS_STILL);
    assert_eq!(
        stays.len(),
        1,
        "vanilla: removePassenger → setServerStillTimeout(10) (:325) pairs \
         idx-19 EXACTLY ONCE as true, got {stays:?}:\n{}",
        fmt_events(&ev2)
    );
    assert!(
        stays[0].1,
        "vanilla: the STAYS_STILL flip is TRUE at dismount (R-D1):\n{}",
        fmt_events(&ev2)
    );
    c.send(out::player_input(0));
    c.assert_healthy();
}

/// VANILLA: the tickCount-60 drain gate (`HappyGhast.java:429-435`): every
/// server tick with `serverStillTimeout > 0` decrements it ONLY while
/// `tickCount > 60` (the ghast's OWN absolute tickCount), then re-runs
/// `setServerStillTimeout` (same value → `syncStayStillFlag` no-op while
/// > 0). A timeout set while tickCount ≤ 60 PERSISTS across the wall; once
/// the ghast passes tickCount 60 it drains 1/tick → 10 drains → STAYS_STILL
/// false on the 10th drained tick (tickCount 70).
/// The timeout is set via the summon NBT `still_timeout:10`
/// (`readAdditionalSaveData` `:555-558` — PROBE-VERIFIED syntax) instead of
/// a mount/dismount: the ghast's tickCount is tied to the SUMMON-COMMAND
/// execution tick, and the AddEntity delivery latency k (ticks between the
/// command execution and the client learning the entity) is SCENE-VARIABLE
/// (probe-red #2: the mount scene observed k=7 — false at t+63; the
/// isolated scene k=0 — false at EXACTLY t+70). With no mount and the
/// player 20 blocks away (no scan re-set — R-D8), the isolated scene is
/// reproducible: the ghast's first tick is t+1 (B-D3), the wall at
/// tickCount 61 = t+61, the 10 decrements run t+61..t+70 → false at
/// EXACTLY t+70.
/// PATH: `{NoAI:1b,still_timeout:10}` ghast at [10.5,64,10.5]; the player
///   20 blocks away at [10.5,64,30.5]; window 72 ticks (bulk to t+70 plus
///   the two-tick settle).
/// EXPECT: idx-19 rows == [(t, true), (t, true), (t+70, false)] EXACTLY —
///   the spawn pairing DOUBLED at T (R-D6 — the NBT timeout pairs
///   idx-19 true at AddEntity + dirty resend, DIAG2-observed), NO row
///   through t+69 (the persists-leg: the wall is an equality-strict
///   `> 60`), the false row at EXACTLY t+70 (the 10-decrement law).
/// WHY: the wall is an absolute per-entity tickCount gate; the exact
///   sequence pins the spawn pairing, the persists-leg AND the
///   10-decrement count in one scene.
/// DETECTS: a drain that ignores the 60 wall, an off-by-one on the wall or
///   the 10-decrement count, a wrong idx-19, a missing/false-extra spawn
///   pairing.
/// LIMITS: NoAI pins the ghast; the player never interacts (the scan
///   re-set law R-D8 is a SEPARATE subject — a player on the ghast head
///   keeps STAYS_STILL true forever and would mask the drain); the ghast's
///   tickCount equals (tick − t) with the AddEntity latency k=0 in this
///   isolated scene shape (DIAG2-verified — the mount scene's k=7 is why
///   the drain law is probed WITHOUT a mount).
async fn sc_hg_timeout_drain_gate(b: &Backend) {
    require_remn_surface(b, "timeout drain gate");
    // The player 20 blocks away: no scanPlayerAboveGhast re-set (R-D8) —
    // the drain law runs in isolation.
    let c = rig(b, "HgDrain", [10.5, GROUND, 30.5]).await;
    set_difficulty(b, &c, "normal", 2).await;
    let m = c.mark();
    let (t, id, _, _) = summon_wait_trim(
        b,
        &c,
        "happy_ghast",
        [10.5, GROUND, 10.5],
        "{NoAI:1b,still_timeout:10}",
    )
    .await;
    // The persists-leg: the wall is tickCount > 60 — through t+69 the
    // timeout PERSISTS (no false row). steps(69) lands the window at t+69.
    steps(b, 69).await;
    b.quiet().await;
    let ev_mid = c.events_since(m);
    let stays_mid = bool_rows(&ev_mid, id, HG_STAYS_STILL);
    assert_eq!(
        stays_mid,
        vec![(t, true), (t, true)],
        "vanilla: the NBT still_timeout:10 pairs idx-19 true DOUBLY at T \
         (R-D6 — the AddEntity bundle + the dirty resend) and NOTHING \
         else through t+69 — the wall is equality-strict `tickCount > 60` \
         (:430), got {stays_mid:?}:\n{}",
        fmt_events(&ev_mid)
    );
    // The drain-leg: tickCount 61..70 = the 10 decrements → false at
    // EXACTLY t+70 (tickCount 70; the ghast's first tick is t+1 — B-D3).
    steps(b, 1).await; // t+70 — the 10th drained tick
    b.quiet().await;
    let ev = c.events_since(m);
    let stays = bool_rows(&ev, id, HG_STAYS_STILL);
    assert_eq!(
        stays,
        vec![(t, true), (t, true), (t + 70, false)],
        "vanilla: the drains run on tickCount 61..70 (10 decrements → 0 → \
         STAYS_STILL false at tickCount 70 = t+70 — :430-435; the isolated \
         DIAG2 probe confirmed false at EXACTLY t+70): got {stays:?}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: the harness equip→ride→sneak-gate trio (HG-L5 + R-D2). The
/// interact with the held `white_harness` runs `mobInteract`
/// (`HappyGhast.java:274-295`): adult + non-empty hand →
/// `interactLivingEntity` → `Equippable.equipOnTarget`
/// (`Equippable.java:96-111` — BODY slot via `setItemSlot`, gated by
/// `isEquippableInSlot` → `canUseSlot(BODY)` = alive ∧ !baby `:264-266`) →
/// `Cb::Equipment` with the BODY wire byte **6** (the packet writes
/// `slotType.ordinal()` — `ClientboundSetEquipmentPacket.write`;
/// `EquipmentSlot.java:14` declaration order MAINHAND 0 … BODY 6). The
/// SECOND interact (hand now empty) rides: `isWearingBodyArmor() &&
/// !isSecondaryUseActive()` → `doPlayerRide` → `startRiding` (`:288-290`) →
/// SetPassengers + GOGGLES_DOWN (the first passenger). The SNEAK negative:
/// after a shift dismount, `isSecondaryUseActive()` true → the ride branch
/// is skipped → `super.mobInteract` → PASS (no SetPassengers, no GOGGLES).
/// PATH: op player + slot 0 `white_harness`; ghast 1.5 away; phase 1:
///   interact (equip); phase 2: interact (ride); phase 3: shift dismount;
///   phase 4: sneak interact.
/// EXPECT: phase 1 — Cb::Equipment(ghast, [(6, white_harness)]); phase 2 —
///   SetPassengers(ghast,[player]) + GOGGLES_DOWN; phase 4 — ZERO
///   SetPassengers(ghast,[player]) + ZERO GOGGLES_DOWN.
/// WHY: the equip packet's slot byte is the Q1 probe of the SET_EQUIPMENT
///   decode; the sneak gate reuses the same ghast (no second fixture).
/// DETECTS: a missing/wrong equipment pairing, a ride that skips the
///   goggles, a sneak interact that rides anyway, a wrong BODY byte.
/// LIMITS: adult only (a baby ghast takes `super.mobInteract` — `:275-277`);
///   the can_equip_harness tag gate is exercised implicitly (the equip
///   SUCCEEDS — a refusal would fail phase 1); the harness item NBT is the
///   bare `white_harness` id (no components).
async fn sc_hg_harness_equip_ride(b: &Backend) {
    require_remn_surface(b, "harness equip/ride");
    let c = rig(b, "HgRide", [10.5, GROUND, 9.0]).await;
    set_difficulty(b, &c, "normal", 2).await;
    super::edge_drops_support::inventory(b, &c, "HgRide", &[(0, "white_harness", 1)]).await;
    let me = c.entity();
    let m = c.mark();
    let (_, id, _, _) =
        summon_wait_trim(b, &c, "happy_ghast", [10.5, GROUND, 10.5], "{NoAI:1b}").await;
    steps(b, 2).await;

    // Phase 1: the equip.
    let m1 = c.mark();
    c.send(out::interact(id, 0, [0.0, 0.5, 0.0], false));
    steps(b, 2).await;
    b.quiet().await;
    let ev1 = c.events_since(m1);
    let equip: Vec<_> = ev1
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::Equipment { id: i, slots } if *i == id => Some((e.tick, slots.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        equip.len(),
        1,
        "vanilla: the harness equip pairs Cb::Equipment EXACTLY ONCE \
         (Equippable.java:99 setItemSlot):\n{}",
        fmt_events(&ev1)
    );
    assert_eq!(
        equip[0].1.len(),
        1,
        "vanilla: one slot in the equipment packet:\n{}",
        fmt_events(&ev1)
    );
    assert_eq!(
        (equip[0].1[0].0, equip[0].1[0].1.name()),
        (6, "white_harness"),
        "vanilla: the BODY wire byte is the EquipmentSlot ORDINAL 6 \
         (ClientboundSetEquipmentPacket.write — slotType.ordinal(); \
         EquipmentSlot.java:14):\n{}",
        fmt_events(&ev1)
    );

    // Phase 2: the second interact rides (body armor + no sneak).
    let m2 = c.mark();
    c.send(out::interact(id, 0, [0.0, 0.5, 0.0], false));
    steps(b, 2).await;
    b.quiet().await;
    let ev2 = c.events_since(m2);
    let pass = super::edge_persist_support::set_passengers_events(&ev2);
    assert!(
        pass.iter()
            .any(|(_, veh, ps)| *veh == id && *ps == vec![me]),
        "vanilla: isWearingBodyArmor + !sneak → doPlayerRide → startRiding \
         (HappyGhast.java:288-290) → SetPassengers(ghast,[player]):\n{}",
        fmt_events(&ev2)
    );
    assert!(
        !sounds_named(&ev2, SND_GOGGLES_DOWN).is_empty(),
        "vanilla: the first passenger plays GOGGLES_DOWN (:306-308):\n{}",
        fmt_events(&ev2)
    );

    // Phase 3: the shift dismount (R-D2) — resets to a non-riding state.
    c.send(out::player_input(32));
    steps(b, 2).await;
    b.quiet().await;
    c.send(out::player_input(0));
    steps(b, 1).await;

    // Phase 4: the sneak interact — body armor worn, but sneak blocks the
    // ride branch (R-D2 — isSecondaryUseActive).
    let m4 = c.mark();
    c.send(out::interact(id, 0, [0.0, 0.5, 0.0], true));
    steps(b, 2).await;
    b.quiet().await;
    let ev4 = c.events_since(m4);
    let pass4 = super::edge_persist_support::set_passengers_events(&ev4);
    assert!(
        !pass4
            .iter()
            .any(|(_, veh, ps)| *veh == id && *ps == vec![me]),
        "vanilla: isSecondaryUseActive() → the ride branch is skipped \
         (HappyGhast.java:288) → super.mobInteract → PASS — no \
         SetPassengers:\n{}",
        fmt_events(&ev4)
    );
    assert!(
        sounds_named(&ev4, SND_GOGGLES_DOWN).is_empty(),
        "vanilla: no ride → no GOGGLES_DOWN:\n{}",
        fmt_events(&ev4)
    );
    c.send(out::player_input(0));
    c.assert_healthy();
}

dual! {
    happyghast_stays_still_flip / stock_happyghast_stays_still_flip => sc_hg_stays_still_flip();
    happyghast_timeout_drain_gate / stock_happyghast_timeout_drain_gate => sc_hg_timeout_drain_gate();
    happyghast_harness_equip_ride / stock_happyghast_harness_equip_ride => sc_hg_harness_equip_ride();
}
