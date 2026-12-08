//! Candidate dual-backend air/effect interaction contracts. Awaiting independent validation.
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event, Spec};
use crate::vanilla_likeness::vanilla;

fn air(c: &Client) -> i32 {
    match c.st().self_meta.get(&1) {
        Some(MetaValue::Int(n)) => *n,
        other => panic!("PRECONDITION: expected observed own air metadata, got {other:?}"),
    }
}

fn air_samples(events: &[Event], me: i32) -> Vec<i32> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == me => values.iter().find_map(|(idx, v)| {
                if *idx == 1 {
                    if let MetaValue::Int(n) = v {
                        Some(*n)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }),
            _ => None,
        })
        .collect()
}

async fn give(b: &Backend, c: &Client, effect: &str) {
    match b {
        Backend::SmolMc(s) => s.fixture_effect(c, effect, 0, 200).await,
        Backend::Stock(s) => {
            s.run(
                &format!("effect give Diver minecraft:{effect} 10 0"),
                "Applied effect",
            )
            .await;
            s.quiet().await;
        }
    }
    let id = vanilla::mob_effect(effect);
    assert!(
        matches!(c.st().effects.get(&id), Some((0, 200, _))),
        "PRECONDITION: effect {effect} must be observed at amplifier 0, duration 200"
    );
}

/// VANILLA: world/effect/MobEffectUtil.java `hasWaterBreathing` includes
/// WATER_BREATHING, CONDUIT_POWER and BREATH_OF_THE_NAUTILUS. The latter alone
/// makes `shouldEffectsRefillAirsupply` false; either of the other two overrides it.
/// PATH: server/level/ServerPlayer.doTick -> LivingEntity.baseTick ->
/// eye-in-water branch -> decreaseAirSupply / increaseAirSupply; `tickEffects`
/// subsequently expires effects. `increaseAirSupply` is min(current+4, max).
/// EXPECT: after a positive underwater air-loss control, breathing effects
/// refill air by 4 per tick to 300, except nautilus alone, which preserves the
/// depleted value. After all effects expire, ordinary underwater loss resumes.
/// DETECTS: conflating the three breathing effects, refilling with nautilus
/// alone, failing to override nautilus, instant refill, incorrect refill rate,
/// exceeding the cap, effects that suppress loss indefinitely after expiration.
/// LIMITS: stock player doTick continues during tick freeze (TickRateManager
/// `isEntityFrozen`, ServerGamePacketListenerImpl.tickPlayer); do not equate
/// world steps or arrival timestamps with player ticks. ServerEntity.sendChanges
/// sends dirty metadata each tracking tick. Inspect the ordered air samples,
/// allowing one already-dirty pre-grant sample. No respiration equipment.
/// Fixture grants effects; subsequent air transitions are observed on wire.
async fn scenario(b: &Backend, effects: &[&str], refills: bool) {
    let c = b.join("Diver").await;
    b.freeze().await;
    for y in 61..=63 {
        b.set_block([0, y, 0], "water", &[("level", "0")]).await;
    }
    b.tick(2).await;
    for y in 61..=63 {
        assert_eq!(
            c.st().block([0, y, 0]),
            Some(vanilla::state("water", &[("level", "0")])),
            "PRECONDITION: water shaft cell y={y}"
        );
    }
    let trace_mark = c.mark();
    b.move_player(&c, "Diver", [0.5, 61.0, 0.5], None).await;
    b.tick_bulk(10).await;
    let me = c.entity();
    let control = air_samples(&c.events_since(trace_mark), me);
    assert!(
        control.len() >= 3 && control.windows(2).all(|v| v[1] == v[0] - 1),
        "PRECONDITION: consecutive underwater air-loss samples: {control:?}"
    );
    assert!(
        (0..=290).contains(&air(&c)),
        "PRECONDITION: positive depleted air"
    );
    for effect in effects {
        give(b, &c, effect).await;
    }
    if refills {
        b.until(&c, 50, "refill to 300", |st| {
            matches!(st.self_meta.get(&1), Some(MetaValue::Int(300)))
        })
        .await;
    } else {
        // Require an observation window while effect is active. Stock players
        // continue ticking even when world steps are paused.
        b.tick_bulk(10).await;
    }
    let final_id = vanilla::mob_effect(effects.last().unwrap());
    let trace = c.events_since(trace_mark);
    let grant = trace.iter().position(|e| matches!(e.pkt, Cb::UpdateMobEffect { id, effect, .. } if id == me && effect == final_id))
        .expect("PRECONDITION: final effect update in trace");
    let depleted = *air_samples(&trace[..grant], me)
        .last()
        .expect("PRECONDITION: air sample before grant");
    assert!(
        (0..=290).contains(&depleted),
        "PRECONDITION: effect granted with depleted air: {depleted}"
    );
    let after_grant = air_samples(&trace[grant + 1..], me);
    // One pending pre-grant decrease can be transmitted after the grant packet.
    let mut previous = depleted;
    let mut observed = after_grant.as_slice();
    if observed.first() == Some(&(depleted - 1)) {
        previous -= 1;
        observed = &observed[1..];
    }
    if refills {
        assert!(
            observed.len() >= 3,
            "refill must not be instantaneous: {after_grant:?}"
        );
        for &sample in observed {
            assert_eq!(
                sample,
                (previous + 4).min(300),
                "effects {effects:?}: refill from {previous}"
            );
            previous = sample;
        }
        assert_eq!(
            previous, 300,
            "breathing effect must restore air to its cap"
        );
    } else {
        assert!(
            observed.is_empty(),
            "nautilus alone preserves depleted air, saw {after_grant:?}"
        );
        assert_eq!(air(&c), previous, "nautilus alone must not refill air");
    }
    for effect in effects {
        assert!(
            c.st().effects.contains_key(&vanilla::mob_effect(effect)),
            "PRECONDITION: {effect} still active at end of observation window"
        );
    }
    // The duration is measured in player ticks. Do not assert an exact stock
    // world-step duration. Wait until the actual removal packets arrive.
    b.tick_bulk(200).await;
    for effect in effects {
        assert!(
            !c.st().effects.contains_key(&vanilla::mob_effect(effect)),
            "PRECONDITION: {effect} expired before loss-resumption check"
        );
    }
    let resume_mark = c.mark();
    b.tick_bulk(5).await;
    let resumed = air_samples(&c.events_since(resume_mark), me);
    assert!(
        resumed.len() >= 3 && resumed.windows(2).all(|v| v[1] == v[0] - 1),
        "air loss resumes at one per player tick after expiry: {resumed:?}"
    );
    c.assert_healthy();
}

macro_rules! paired {
    ($name:ident, $effects:expr, $refills:expr) => {
        mod $name {
            use super::*;
            #[tokio::test(start_paused = true)]
            async fn smolmc() {
                let b = Backend::smolmc(Spec::survival()).await;
                scenario(&b, $effects, $refills).await;
            }
            #[tokio::test]
            #[ignore = "needs the stock 26.3 reference server"]
            async fn stock() {
                let b = Backend::stock("smolmc-flat").await;
                scenario(&b, $effects, $refills).await;
            }
        }
    };
}
paired!(water_breathing_refills, &["water_breathing"], true);
paired!(conduit_power_refills, &["conduit_power"], true);
paired!(
    nautilus_preserves_depleted_air,
    &["breath_of_the_nautilus"],
    false
);
paired!(
    water_breathing_overrides_nautilus,
    &["breath_of_the_nautilus", "water_breathing"],
    true
);
paired!(
    conduit_power_overrides_nautilus,
    &["breath_of_the_nautilus", "conduit_power"],
    true
);
