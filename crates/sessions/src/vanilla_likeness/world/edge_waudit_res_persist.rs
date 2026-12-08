//! Player data persisted across a logout and rejoin, for fields not covered
//! by `edge_dims_persist` (World audit, residual slice). Status: awaiting
//! independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/players/PlayerList.java` `remove` 308-334: `save(player)`
//!   (→ `PlayerDataStorage.save` → `addAdditionalSaveData`), then every
//!   ender pearl of the player is `setRemoved(UNLOADED_WITH_PLAYER)`, then
//!   the player is removed. `placeNewPlayer` 190-205 sends
//!   `player.sendPostEffects()` once while joining.
//! - `server/network/config/PrepareSpawnTask.java` 244 →
//!   `ServerPlayer.loadAndSpawnEnderPearls` 574-597 (`EntityType
//!   .loadEntityRecursive` + `addWithUUID`: same UUID, saved position).
//! - `world/entity/player/Player.java`: `Score` saved 663 / loaded 640
//!   (`setScore`); `giveExperiencePoints` 1487-1488 calls
//!   `increaseScore(i)`, `giveExperienceLevels` does not; entity data
//!   `DATA_SCORE_ID` (INT), `DATA_SHOULDER_PARROT_LEFT/RIGHT`
//!   (OPTIONAL_UNSIGNED_INT: 0 = empty, variant id + 1);
//!   `extractParrotVariant` 1752-1762 (`Variant` via `LEGACY_CODEC` = int).
//!   Entity data indices: `Entity` 0-7, `LivingEntity` 8-14, `Avatar` 15-16,
//!   `Player` 17 absorption, 18 score, 19 left shoulder, 20 right shoulder.
//! - `server/level/ServerPlayer.java`: `ShoulderEntityLeft/Right` saved
//!   487-493, loaded 467-468 → `setShoulderEntityLeft` 2432-2435 (sets the
//!   entity data); `setEntityOnShoulder` (left first); `post_effects` saved
//!   486, loaded 462-466 (list order kept); `saveEnderPearls` 553-571.
//! - `world/entity/animal/parrot/ShoulderRidingEntity.java`,
//!   `world/entity/ai/goal/LandOnOwnersShoulderGoal.java` (after 100 ticks
//!   of `rideCooldownCounter` an owned parrot whose box intersects its
//!   on-ground owner sits on the shoulder and is discarded).
//! - `world/entity/projectile/Projectile.java` `readAdditionalSaveData` 120
//!   → `ThrownEnderpearl.setOwner` 51-55 → `registerToCurrentOwner` (a
//!   summoned pearl with `Owner` joins the owner's pearl set).
//! - `ServerEntity.sendPairingData` sends a tracked entity's non-default
//!   data to a new watcher.
use super::edge_cmds_support::{op, run_key};
use super::edge_dims_support::*;
use super::edge_session_support::uuid_ints;
use super::edge_waudit_cmd_support::post_effects;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, ClientState, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

macro_rules! dual {
    ($($(#[$m:meta])* $smol:ident / $stock:ident => $scenario:ident;)*) => {$(
        $(#[$m])*
        #[tokio::test(start_paused = true)]
        async fn $smol() {
            let mut r = Rig::smolmc(Spec::survival(), stringify!($smol)).await;
            $scenario(&mut r).await;
        }
        $(#[$m])*
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let mut r = Rig::stock("smolmc-flat").await;
            $scenario(&mut r).await;
        }
    )*};
}

const SCORE: u8 = 18;
const SHOULDER_LEFT: u8 = 19;
const P: &str = "ResP";
const W: &str = "ResW";
const W_POS: [f64; 3] = [4.5, 64.0, 0.5];

fn meta_of(st: &ClientState, id: i32, index: u8) -> Option<MetaValue> {
    st.entities
        .get(&id)
        .and_then(|e| e.meta.get(&index).cloned())
}

fn ints(u: [u8; 16]) -> String {
    let v: Vec<String> = uuid_ints(u).iter().map(i32::to_string).collect();
    format!("[I;{}]", v.join(","))
}

/// Owner P and watcher W (4 blocks away, tracking P).
async fn pair(r: &Rig) -> (Client, Client) {
    let p = r.join(P).await;
    r.place(&p, P, [0.5, 64.0, 0.5], Some((0.0, 0.0))).await;
    let w = r.join(W).await;
    r.place(&w, W, W_POS, Some((0.0, 0.0))).await;
    let pid = p.entity();
    r.wait(&w, 20, "PRECONDITION: W tracks P", |st| {
        st.entities.contains_key(&pid)
    })
    .await;
    (p, w)
}

/// VANILLA: module docs (`giveExperiencePoints` → `increaseScore`, `Score`
///   save/load, pairing data).
/// EXPECT: `/xp add P 3 levels` changes no score (no data index 18 for P
///   reaches W within 5 ticks); `/xp add P 7 points` → W receives P's data
///   18 = 7; after P and W log out and back in, W's pairing data for the
///   new P entity has 18 = 7.
/// DETECTS: score not persisted (reset to 0 on rejoin), levels counted as
///   score, score not synced to trackers.
async fn score(r: &mut Rig) {
    let (p, w) = pair(r).await;
    let pid = p.entity();
    let m = w.mark();
    r.admin(
        &p,
        &format!("xp add {P} 3 levels"),
        "experience levels to",
        "commands.experience.add.levels.success.single",
    )
    .await;
    r.b().tick(5).await;
    let ev = w.events_since(m);
    let score_updates = ev.iter().any(|e| match &e.pkt {
        Cb::EntityData { id, values } if *id == pid => values.iter().any(|(k, _)| *k == SCORE),
        _ => false,
    });
    assert!(
        !score_updates,
        "levels do not change the score:\n{}",
        fmt_events(&ev)
    );
    r.admin(
        &p,
        &format!("xp add {P} 7 points"),
        "experience points to",
        "commands.experience.add.points.success.single",
    )
    .await;
    r.wait(&w, 10, "W sees P's score 7", |st| {
        meta_of(st, pid, SCORE) == Some(MetaValue::Int(7))
    })
    .await;
    let mut v = r.rejoin(vec![p, w], &[P, W]).await;
    let w = v.remove(1);
    let p = v.remove(0);
    let pid = p.entity();
    r.wait(&w, 20, "W tracks the rejoined P", |st| {
        st.entities.contains_key(&pid)
    })
    .await;
    r.b().tick(2).await;
    let got = meta_of(&w.st(), pid, SCORE);
    assert_eq!(
        got,
        Some(MetaValue::Int(7)),
        "score after rejoin (W's pairing data)"
    );
    healthy(&p);
    healthy(&w);
}

/// VANILLA: module docs (`LandOnOwnersShoulderGoal`, `ShoulderEntityLeft`
///   save/load, `DATA_SHOULDER_PARROT_LEFT`).
/// SETUP: a parrot `{Owner: P, Variant: 2, PersistenceRequired: 1b}`
///   summoned at P's feet, ticked 101 times; if it has not landed it is
///   teleported onto P (as in `combat::edge_audit_events` shoulder rows).
/// EXPECT: W sees the parrot removed and P's data 19 = 3 (green, id 2 + 1);
///   after both rejoin, W's pairing data for P has 19 = 3 and W tracks no
///   parrot (the shoulder parrot is not respawned).
/// DETECTS: shoulder parrots lost on logout, dropped as an entity on
///   rejoin, or restored with the wrong variant.
async fn shoulder(r: &mut Rig) {
    let (p, w) = pair(r).await;
    let pid = p.entity();
    let parrot_kind = vanilla::entity_type("parrot");
    let m0 = w.mark();
    r.admin(
        &p,
        &format!(
            "summon minecraft:parrot 0.5 64 0.5 {{Owner:{},Variant:2,PersistenceRequired:1b}}",
            ints(p.uuid())
        ),
        "Summoned new",
        "commands.summon.success",
    )
    .await;
    r.wait(&w, 20, "PRECONDITION: W sees the parrot", move |st| {
        st.events[m0..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == parrot_kind))
    })
    .await;
    let parrot = w
        .events_since(m0)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == parrot_kind => Some(id),
            _ => None,
        })
        .unwrap();
    let landed = move |ev: &[Event]| {
        ev.iter()
            .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&parrot)))
    };
    r.b().tick(101).await;
    if !landed(&w.events_since(m0)) {
        r.admin(
            &p,
            &format!("tp @e[type=minecraft:parrot,limit=1] {P}"),
            "Teleported ",
            "commands.teleport.success.entity.single",
        )
        .await;
    }
    r.wait(
        &w,
        40,
        "PRECONDITION: parrot landed on P's shoulder",
        move |st| {
            st.events[m0..]
                .iter()
                .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&parrot)))
        },
    )
    .await;
    r.wait(
        &w,
        10,
        "W sees P's left shoulder parrot (variant 2)",
        |st| meta_of(st, pid, SHOULDER_LEFT) == Some(MetaValue::OptUnsignedInt(3)),
    )
    .await;
    let mut v = r.rejoin(vec![p, w], &[P, W]).await;
    let w = v.remove(1);
    let p = v.remove(0);
    let pid = p.entity();
    r.wait(&w, 20, "W tracks the rejoined P", |st| {
        st.entities.contains_key(&pid)
    })
    .await;
    r.b().tick(5).await;
    let (shoulder, parrots) = {
        let st = w.st();
        (
            meta_of(&st, pid, SHOULDER_LEFT),
            st.entities
                .values()
                .filter(|e| e.kind == parrot_kind)
                .count(),
        )
    };
    assert_eq!(
        shoulder,
        Some(MetaValue::OptUnsignedInt(3)),
        "left shoulder parrot after rejoin"
    );
    assert_eq!(parrots, 0, "no parrot entity respawned on rejoin");
    healthy(&p);
    healthy(&w);
}

/// VANILLA: module docs (`saveEnderPearls`, `PlayerList.remove`,
///   `loadAndSpawnEnderPearls`).
/// SETUP: an ender pearl owned by P summoned at (2.5, 70, 0.5) with
///   `NoGravity` and zero `Motion` (it never moves or hits anything).
/// EXPECT: after P and W log out and back in, W tracks exactly one
///   ender_pearl, with the same UUID and the same position (2.5, 70.0,
///   0.5) as before the logout.
/// DETECTS: pearls dropped on logout, respawned with a new UUID or at
///   another position, or duplicated (not removed with the owner).
async fn pearl(r: &mut Rig) {
    let (p, w) = pair(r).await;
    let kind = vanilla::entity_type("ender_pearl");
    let m0 = w.mark();
    r.admin(
        &p,
        &format!(
            "summon minecraft:ender_pearl 2.5 70.0 0.5 {{Owner:{},NoGravity:1b,Motion:[0.0d,0.0d,0.0d]}}",
            ints(p.uuid())
        ),
        "Summoned new",
        "commands.summon.success",
    )
    .await;
    r.wait(&w, 20, "PRECONDITION: W sees the pearl", move |st| {
        st.events[m0..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == kind))
    })
    .await;
    let (uuid, pos) = w
        .events_since(m0)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity {
                uuid, kind: k, pos, ..
            } if k == kind => Some((uuid, pos)),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        pos,
        [2.5, 70.0, 0.5],
        "PRECONDITION: summoned pearl position"
    );
    r.b().tick(2).await;
    let mut v = r.rejoin(vec![p, w], &[P, W]).await;
    let w = v.remove(1);
    let p = v.remove(0);
    r.wait(&w, 20, "W tracks a pearl after the rejoin", |st| {
        st.entities.values().any(|e| e.kind == kind)
    })
    .await;
    r.b().tick(2).await;
    let pearls: Vec<([u8; 16], [f64; 3])> = w
        .st()
        .entities
        .values()
        .filter(|e| e.kind == kind)
        .map(|e| (e.uuid, e.pos))
        .collect();
    assert_eq!(
        pearls,
        vec![(uuid, [2.5, 70.0, 0.5])],
        "pearl restored with its UUID and position"
    );
    healthy(&p);
    healthy(&w);
}

/// PostEffects payloads in `ev`.
fn post_effect_lists(ev: &[Event]) -> Vec<Vec<String>> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::POST_EFFECTS)
        .map(|e| post_effects(&e.raw))
        .collect()
}

/// VANILLA: module docs (`placeNewPlayer` → `sendPostEffects`,
///   `post_effects` save/load).
/// EXPECT: a fresh player's join carries exactly one PostEffects with an
///   empty list; after `posteffect add @s edge:fx` and `edge:fy` and a
///   rejoin, the join carries exactly one PostEffects ["edge:fx",
///   "edge:fy"] (insertion order).
/// DETECTS: post effects not persisted, re-ordered, or sent twice at join.
async fn post_effects_persist(r: &mut Rig) {
    let p = r.join(P).await;
    let first = post_effect_lists(&p.events_since(0));
    assert_eq!(first, vec![Vec::<String>::new()], "fresh join PostEffects");
    op(r.b(), &p).await;
    for id in ["edge:fx", "edge:fy"] {
        run_key(
            r.b(),
            &p,
            &format!("posteffect add @s {id}"),
            "commands.posteffect.add.success.single",
        )
        .await;
    }
    r.b().tick(2).await;
    let p = r.rejoin(vec![p], &[P]).await.remove(0);
    r.b().tick(2).await;
    let ev = p.events_since(0);
    assert_eq!(
        post_effect_lists(&ev),
        vec![vec!["edge:fx".to_owned(), "edge:fy".to_owned()]],
        "join PostEffects after rejoin:\n{}",
        fmt_events(&ev)
    );
    healthy(&p);
}

dual! {
    player_score_persists_across_rejoin / stock_player_score_persists_across_rejoin => score;
    shoulder_parrot_persists_across_rejoin / stock_shoulder_parrot_persists_across_rejoin => shoulder;
    owned_ender_pearl_persists_across_rejoin / stock_owned_ender_pearl_persists_across_rejoin => pearl;
    post_effects_persist_across_rejoin / stock_post_effects_persist_across_rejoin => post_effects_persist;
}
