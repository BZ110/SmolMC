//! `/kill` and entity counts: one RemoveEntities per entity, immediate
//! removal of non-living entities vs the 20-tick death of mobs, entity id
//! allocation after removals, 100 summoned mobs, and the cramming
//! threshold (Awaiting validation).
use super::edge_spawn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::Cb;

/// VANILLA: `server/commands/KillCommand.java` `kill`: `entity.kill(level)`
///   per target, then `CommandResponseTracker` feedback
///   (`commands.kill.success.multiple` [count]). `Entity.kill` →
///   `remove(KILLED)` at once (arrows); `LivingEntity.kill` →
///   `hurtServer(genericKill, Float.MAX_VALUE)` → `die` → EntityEvent 3,
///   then `tickDeath` removes after `deathTime >= 20` (20 ticks later).
///   Removal: `ServerEntity.removePairing` is the only sender of
///   `ClientboundRemoveEntitiesPacket` and always lists exactly one id
///   (`new int[]{entity.getId()}`). Ids: `ServerLevel.getNextEntityId` takes
///   `ENTITY_COUNTER.incrementAndGet()` (skipping tracked ids), so ids
///   are never reused and grow with creation order.
/// EXPECT: 100 NoAI cows pair with 100 distinct ids and UUIDs; killing 4
///   arrows replies success.multiple [4] and sends 4 single-id
///   RemoveEntities in the reply tick; killing the cows replies [100],
///   sends 100 EntityEvent 3 in the reply tick and 100 single-id
///   RemoveEntities exactly 20 ticks later; three cows summoned afterwards
///   get strictly increasing ids above every id seen before.
/// DETECTS: batched RemoveEntities, delayed arrow removal, mob removal
///   without the death delay, entity id reuse.
async fn kill_removal_packets_and_id_rules(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let positions: Vec<[f64; 3]> = (0..100)
        .map(|i| {
            [
                -9.5 + 2.0 * (i % 10) as f64,
                64.0,
                3.5 + 2.0 * (i / 10) as f64,
            ]
        })
        .collect();
    let cows = summon_batch(b, &c, "cow", &positions, "{NoAI:1b}").await;
    let ev = c.events_since(0);
    let mut uuids: Vec<[u8; 16]> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, uuid, .. } if cows.contains(&id) => Some(uuid),
            _ => None,
        })
        .collect();
    uuids.sort();
    uuids.dedup();
    let mut distinct = cows.clone();
    distinct.sort();
    distinct.dedup();
    assert_eq!(
        (distinct.len(), uuids.len()),
        (100, 100),
        "100 summons: 100 distinct ids and UUIDs"
    );
    let mut arrows = Vec::new();
    for i in 0..4 {
        let s = summon(
            b,
            &c,
            "arrow",
            [-3.5 + 2.0 * f64::from(i), 66.0, 25.5],
            "{NoGravity:1b}",
        )
        .await;
        arrows.push(s.id);
    }
    let m = c.mark();
    let (t, ev) = ok(
        b,
        &c,
        "kill @e[type=minecraft:arrow]",
        "commands.kill.success.multiple",
    )
    .await;
    assert_eq!(
        args_of(&t).iter().map(flat).collect::<Vec<_>>(),
        vec!["4"],
        "arrow kill count"
    );
    let reply_tick = msgs_at(&ev).first().map(|x| x.0).unwrap();
    let rem = removals(&c.events_since(m));
    let mut got: Vec<(i64, Vec<i32>)> = rem
        .into_iter()
        .filter(|(_, ids)| ids.iter().any(|i| arrows.contains(i)))
        .map(|(tk, ids)| (tk as i64 - reply_tick as i64, ids))
        .collect();
    got.sort();
    let mut want: Vec<(i64, Vec<i32>)> = arrows.iter().map(|a| (0, vec![*a])).collect();
    want.sort();
    assert_eq!(
        got, want,
        "arrow removals: one single-id packet each, in the reply tick"
    );

    let m = c.mark();
    let (t, ev) = ok(
        b,
        &c,
        "kill @e[type=minecraft:cow]",
        "commands.kill.success.multiple",
    )
    .await;
    assert_eq!(
        args_of(&t).iter().map(flat).collect::<Vec<_>>(),
        vec!["100"],
        "cow kill count"
    );
    let t_kill = msgs_at(&ev).first().map(|x| x.0).unwrap();
    b.tick_bulk(19).await;
    b.tick(2).await;
    let ev = c.events_since(m);
    let deaths = cows
        .iter()
        .filter(|id| {
            entity_events(&ev, **id)
                .iter()
                .any(|(tk, e)| *e == 3 && *tk == t_kill)
        })
        .count();
    let rem: Vec<(u64, Vec<i32>)> = removals(&ev)
        .into_iter()
        .filter(|(_, ids)| ids.iter().any(|i| cows.contains(i)))
        .collect();
    let bad: Vec<&(u64, Vec<i32>)> = rem
        .iter()
        .filter(|(tk, ids)| ids.len() != 1 || *tk != t_kill + 20)
        .collect();
    assert!(
        deaths == 100 && rem.len() == 100 && bad.is_empty(),
        "cows: 100 EntityEvent 3 in the kill tick ({deaths}), 100 single-id RemoveEntities at +20 ({}); off packets {:?}",
        rem.len(),
        bad.iter().take(5).collect::<Vec<_>>()
    );
    let seen_max = adds(&c.events_since(0)).iter().map(|a| a.1).max().unwrap();
    let mut fresh = Vec::new();
    for i in 0..3 {
        fresh.push(
            summon(
                b,
                &c,
                "cow",
                [-3.5 + 3.0 * f64::from(i), 64.0, 27.5],
                "{NoAI:1b}",
            )
            .await
            .id,
        );
    }
    assert!(
        fresh[0] > seen_max && fresh[0] < fresh[1] && fresh[1] < fresh[2],
        "ids after removals: strictly increasing above every earlier id {seen_max}; got {fresh:?}"
    );
    c.assert_healthy();
}

/// VANILLA: `LivingEntity.pushEntities` (run from `aiStep`, also without
///   AI): cramming damage needs `pushableEntities.size() >
///   maxCramming - 1` (gamerule `max_entity_cramming` default 24,
///   `GameRules.MAX_ENTITY_CRAMMING`); 24 mobs in one spot each see 23.
/// EXPECT: 24 NoAI cows summoned at one position: in 300 ticks no
///   DamageEvent, no health update after pairing, no removal.
/// DETECTS: an off-by-one cramming threshold (>= 24 instead of > 23).
/// LIMITS: 25 cows would take cramming damage only with probability 1/4
///   per cow per tick; that random partner row is not asserted.
async fn cramming_threshold_24_never_damages(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let positions = vec![[3.5, 64.0, 6.5]; 24];
    let cows = summon_batch(b, &c, "cow", &positions, "{NoAI:1b}").await;
    let m = c.mark();
    b.tick_bulk(300).await;
    let ev = c.events_since(m);
    let hurt: Vec<i32> = cows
        .iter()
        .copied()
        .filter(|id| {
            !damage_ticks(&ev, *id).is_empty()
                || !data_values(&ev, *id, 9).is_empty()
                || !removed_ticks(&ev, *id).is_empty()
        })
        .collect();
    assert!(
        hurt.is_empty(),
        "24 crammed cows: no cramming damage in 300 ticks; hurt/removed {hurt:?}\n{}",
        fmt_events(&ev[..ev.len().min(60)])
    );
    c.assert_healthy();
}

dual! {
    kill_sends_one_remove_per_entity_and_ids_are_never_reused => kill_removal_packets_and_id_rules();
    cramming_never_damages_at_twenty_four_mobs => cramming_threshold_24_never_damages();
}
