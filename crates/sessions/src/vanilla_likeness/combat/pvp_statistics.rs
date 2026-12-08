//! Wire-visible player damage, blocking, and kill statistics.

use super::pvp_layers::{effect, hit, prepare};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use std::collections::BTreeMap;

// Registration order in Stats.java. StatType.streamCodec sends the ID
// within the type's own registry after the top-level stat-type ID.
const KILLED_BY: i32 = 7;
const CUSTOM: i32 = 8;
const DAMAGE_DEALT: (i32, i32) = (CUSTOM, 25);
const DAMAGE_DEALT_ABSORBED: (i32, i32) = (CUSTOM, 26);
const DAMAGE_DEALT_RESISTED: (i32, i32) = (CUSTOM, 27);
const DAMAGE_TAKEN: (i32, i32) = (CUSTOM, 28);
const BLOCKED_BY_SHIELD: (i32, i32) = (CUSTOM, 29);
const DAMAGE_ABSORBED: (i32, i32) = (CUSTOM, 30);
const DAMAGE_RESISTED: (i32, i32) = (CUSTOM, 31);
const DEATHS: (i32, i32) = (CUSTOM, 32);
const PLAYER_KILLS: (i32, i32) = (CUSTOM, 35);

async fn stats(b: &Backend, client: &Client) -> BTreeMap<(i32, i32), i32> {
    let mark = client.mark();
    client.send(out::client_command(1));
    b.until(client, 5, "AwardStats after RequestStats", |state| {
        state.events[mark..]
            .iter()
            .any(|event| event.id == vanilla::play_cb::AWARD_STATS)
    })
    .await;
    let events = client.events_since(mark);
    let mut replies = events
        .iter()
        .filter(|event| event.id == vanilla::play_cb::AWARD_STATS);
    let packet = replies.next().expect("AwardStats");
    assert!(replies.next().is_none(), "one AwardStats reply per request");
    // ClientboundAwardStatsPacket.STREAM_CODEC: map size, each
    // (Stat.STREAM_CODEC, VAR_INT stat value). Order is immaterial.
    let mut decoder = Rd::new(&packet.raw);
    let count = decoder.varint().unwrap();
    assert!(count >= 0, "negative stats map size");
    let mut values = BTreeMap::new();
    for _ in 0..count {
        let stat_type = decoder.varint().unwrap();
        let stat = decoder.varint().unwrap();
        let value = decoder.varint().unwrap();
        assert!(
            values.insert((stat_type, stat), value).is_none(),
            "duplicate stat entry"
        );
    }
    decoder.finish().unwrap();
    values
}

/// VANILLA: Player.damageStatsAndHearts, Player.actuallyHurt,
/// LivingEntity.hurtServer, ServerPlayer.die/awardKillScore, Stats.java,
/// ServerGamePacketListenerImpl.handleClientCommand, ServerStatsCounter.sendStats.
/// PATH: a player holds a shield or takes three real fully charged sword
/// strikes, then both sides request stats through the play connection.
/// EXPECT: full blocks add 70 to the victim's blocked stat and do not
/// award damage dealt or taken. Successful hits publish cumulative totals
/// in tenths. The lethal third strike adds 70 to damage taken, 60 to
/// damage dealt, and increments death/kill counters. A second request
/// without another strike omits these already-sent dirty entries.
/// DETECTS: attributing shielded damage to health, cumulative/delta
/// confusion, treating overkill identically in both stats, or replaying
/// clean combat stats at every request.
/// LIMITS: unenchanted diamond sword, alone except for the two players.
async fn combat_stats(b: &Backend, shielded: bool) {
    let shield = [(OFFHAND, "shield", 1)];
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "diamond_sword", 1)],
        if shielded { &shield } else { &[] },
    )
    .await;
    if shielded {
        d.send_all(vec![
            out::use_item(1, 1, YAW_NEG_X, 0.0),
            out::client_tick_end(),
        ]);
        b.quiet().await;
        b.tick_bulk(6).await;
        assert!(
            matches!(a.st().entities.get(&d.entity()).and_then(|e| e.meta.get(&8)),
            Some(MetaValue::Byte(flags)) if flags & 3 == 3),
            "PRECONDITION offhand shield is active"
        );
    }
    let strikes = if shielded { 1 } else { 3 };
    for count in 1..=strikes {
        let (_, damage) = hit(b, &a, &d).await;
        let remaining = if shielded {
            20
        } else {
            (20 - 7 * count).max(0)
        };
        assert_health(&d, remaining as f32, "strike before RequestStats");
        let player_hit = if shielded {
            vec![]
        } else {
            vec![(player_attack_type(&d), a.entity(), a.entity(), None)]
        };
        assert_eq!(
            damage_events(&damage, d.entity()),
            player_hit,
            "strike source before RequestStats"
        );

        let a_stats = stats(b, &a).await;
        let d_stats = stats(b, &d).await;
        if shielded {
            assert_eq!(a_stats.get(&DAMAGE_DEALT), None);
            assert_eq!(d_stats.get(&DAMAGE_TAKEN), None);
            assert_eq!(d_stats.get(&BLOCKED_BY_SHIELD), Some(&70));
        } else {
            assert_eq!(a_stats.get(&DAMAGE_DEALT), Some(&((20 - remaining) * 10)));
            assert_eq!(d_stats.get(&DAMAGE_TAKEN), Some(&(70 * count)));
            if count == 3 {
                assert_eq!(a_stats.get(&PLAYER_KILLS), Some(&1));
                assert_eq!(d_stats.get(&DEATHS), Some(&1));
                assert_eq!(
                    d_stats.get(&(KILLED_BY, vanilla::entity_type("player"))),
                    Some(&1)
                );
            } else {
                assert_eq!(a_stats.get(&PLAYER_KILLS), None);
                assert_eq!(d_stats.get(&DEATHS), None);
            }
        }
        let a_again = stats(b, &a).await;
        let d_again = stats(b, &d).await;
        for key in [DAMAGE_DEALT, PLAYER_KILLS] {
            assert!(
                !a_again.contains_key(&key),
                "clean attacker stat {key:?} was sent a second time"
            );
        }
        for key in [
            DAMAGE_TAKEN,
            BLOCKED_BY_SHIELD,
            DEATHS,
            (KILLED_BY, vanilla::entity_type("player")),
        ] {
            assert!(
                !d_again.contains_key(&key),
                "clean defender stat {key:?} was sent a second time"
            );
        }
        if count < strikes {
            b.move_player(&d, "PvpDefender", B_POS, Some((YAW_NEG_X, 0.0)))
                .await;
            d.send_all(vec![
                out::move_pos_rot(B_POS, YAW_NEG_X, 0.0, true),
                out::client_tick_end(),
            ]);
            b.quiet().await;
            b.tick_bulk(20).await;
        }
    }
    a.assert_healthy();
    d.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn damage_totals_and_lethal_overkill() {
    combat_stats(&Backend::smolmc(Spec::survival()).await, false).await;
}

#[tokio::test(start_paused = true)]
async fn full_shield_block_has_its_own_stat() {
    combat_stats(&Backend::smolmc(Spec::survival()).await, true).await;
}

#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_damage_totals_and_lethal_overkill() {
    combat_stats(&Backend::stock("smolmc-flat").await, false).await;
}

#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_full_shield_block_has_its_own_stat() {
    combat_stats(&Backend::stock("smolmc-flat").await, true).await;
}

/// VANILLA: CombatRules.getDamageAfterAbsorb, LivingEntity
/// .getDamageAfterMagicAbsorb, Player.actuallyHurt and damageStatsAndHearts.
/// EXPECT: armor reduces a Strength I sword hit from 10 to 6, Resistance I
/// reduces 6 to 4.8, and Absorption I pays 4 of those 4.8 points. Combat
/// stats on the player record 12 resisted, 40 absorbed, and 8 taken in
/// tenths. The attacker records 8 dealt. The Player path does not credit
/// either of the attacker-side mitigation counters against a player victim.
/// DETECTS: recording raw instead of mitigated damage or awarding another
/// victim type's counters for a player.
async fn mitigation_stats(b: &Backend) {
    let armor = [
        (HEAD, "iron_helmet", 1),
        (CHEST, "iron_chestplate", 1),
        (LEGS, "iron_leggings", 1),
        (FEET, "iron_boots", 1),
    ];
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "diamond_sword", 1)], &armor).await;
    effect(b, &a, "PvpAttacker", "strength", 0).await;
    effect(b, &d, "PvpDefender", "resistance", 0).await;
    effect(b, &d, "PvpDefender", "absorption", 0).await;
    let (_, de) = hit(b, &a, &d).await;
    assert_health(&d, 19.2, "layered mitigation before requesting stats");
    assert_eq!(
        damage_events(&de, d.entity()),
        [(player_attack_type(&d), a.entity(), a.entity(), None)]
    );
    let dealt = stats(b, &a).await;
    let taken = stats(b, &d).await;
    assert_eq!(dealt.get(&DAMAGE_DEALT), Some(&8));
    assert_eq!(dealt.get(&DAMAGE_DEALT_ABSORBED), None);
    assert_eq!(dealt.get(&DAMAGE_DEALT_RESISTED), None);
    assert_eq!(taken.get(&DAMAGE_TAKEN), Some(&8));
    assert_eq!(taken.get(&DAMAGE_ABSORBED), Some(&40));
    assert_eq!(taken.get(&DAMAGE_RESISTED), Some(&12));
    a.assert_healthy();
    d.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn armor_resistance_and_absorption_are_accounted_separately() {
    mitigation_stats(&Backend::smolmc(Spec::survival()).await).await;
}

#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_armor_resistance_and_absorption_are_accounted_separately() {
    mitigation_stats(&Backend::stock("smolmc-flat").await).await;
}
