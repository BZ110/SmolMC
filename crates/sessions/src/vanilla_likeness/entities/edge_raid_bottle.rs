//! `entities::edge_raid_bottle` — the ominous bottle item chain: the
//! `ominous_bottle_amplifier` component (0..=4) through consumption into the
//! Bad Omen effect (Awaiting validation).
//!
//! Source map (full citations in `edge_raid_support.rs`):
//! `Items.java:1968` (default component `OminousBottleAmplifier(0)`),
//! `OminousBottleAmplifier.java` (value `intRange(0, 4)`,
//! `EFFECT_DURATION = 120000`, `onConsume` → `BAD_OMEN` 120000 ticks at the
//! component value, ambient/visible false, showIcon true),
//! `Consumables.java:18` (`defaultDrink()` 1.6 s = 32 ticks +
//! `soundAfterConsume(OMINOUS_BOTTLE_DISPOSE)`),
//! `Consumable.java:96-121` (the source derives an `entity.generic.drink`
//! sound — vol 0.5, pitch ∈ [0.9, 1.0), PLAYERS source — during use
//! (`ItemStack.onUseTick` :1192-1197) AND at completion (`onConsume` :62) —
//! but the RUNNING reference server sent NONE in 3/3 observed completions
//! (full windows, amps 0/2): a documented observed-vs-source divergence the
//! witnesses assert around — see `assert_completion`),
//! `consume_effects/PlaySoundConsumeEffect.java` :27-30 (dispose sound:
//! PLAYERS, vol 1.0, pitch 1.0, at `user.blockPosition()` — and
//! `Level.playSound(BlockPos)` :364-366 adds +0.5 on every axis),
//! `MobEffect.onEffectAdded` :102-106 (the effect's soundOnAdded —
//! `event.mob_effect.bad_omen` — plays at the EXACT entity position via
//! `Entity.playSound` :1604-1608), `ServerPlayer.completeUsingItem`
//! :1774-1780 (EntityEvent 9 FIRST, then `Consumable.onConsume` :59-80:
//! omen effect (+ soundOnAdded) → dispose sound → game event →
//! `stack.consume(1)`; survival loses the bottle — `ItemStack.consume`
//! :1177-1182 — creative keeps it),
//! `ClientboundUpdateMobEffectPacket` (own-player ADD blend=true → flags
//! 0|0|4|8 = 12 for the bottle's BAD_OMEN instance).
//!
//! SmolMC: `/give` of the bottle (with or without the component) is part of
//! the item-registry surface, but the `Action::Use` path handles buckets and
//! armor only (`replication/combat.rs`) — no consumable chain exists, so the
//! drink scenarios fail at the EntityEvent-9 precondition (uniform MISSING
//! mask: consumable item-use unimplemented). The stock witnesses carry the
//! contract.

use super::edge_drops_support::{clear, cmd};
// The `/`-form `dual!` (SmolMC test + ignored stock witness per scenario)
// from `edge_phys_support`; the explicit import shadows the differently
// shaped `dual!` re-exported by the `edge_spawn_support` glob below.
use super::edge_phys_support::dual;
use super::edge_raid_support::*;
use super::edge_sounds_support::{hits_named, sound_hits};
use super::edge_spawn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Text;
use crate::vanilla_likeness::harness::packets::{Cb, Component, out};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

/// Send + wait for a command reply whose translation key is `key`. Unlike
/// `edge_drops_support::cmd` (top-level `translate` only), this matcher
/// accepts BOTH reply wire shapes:
/// - success: `CommandSourceStack.sendSuccess` delivers the message directly
///   → the top-level `translate` key;
/// - failure: `CommandSourceStack.sendFailure` wraps the message as
///   `Component.empty().append(message).withStyle(RED)` — SmolMC mirrors this
///   exactly (`commands/source.rs:198-202`) → the key rides in `extra[]`,
///   `translate_key()` is None and the flattened `plain()` text IS the key
///   (the harness `plain()` walks `translate` + `extra`, codec.rs:343-374).
/// Match contract: the established `key_matches` shape
/// (world/edge_social_support.rs:61-67) — top-level translate == key, or
/// plain == key, or plain starts with `key[`.
async fn cmd_flex(b: &Backend, c: &Client, command: &str, key: &str) {
    let flex = |t: &Text| {
        t.translate_key() == Some(key) || {
            let p = t.plain();
            p == key || p.starts_with(&format!("{key}["))
        }
    };
    let hit = |e: &Event| matches!(&e.pkt, Cb::SystemChat { text, overlay: false } if flex(text));
    let mark = c.mark();
    c.send(out::chat_command(command));
    match b {
        Backend::SmolMc(s) => {
            s.settle().await;
            s.until(c, 10, &format!("reply to `/{command}`"), |st| {
                st.events[mark..].iter().any(|e| hit(e))
            })
            .await;
        }
        Backend::Stock(s) => {
            for _ in 0..60 {
                s.quiet().await;
                if c.events_since(mark).iter().any(|e| hit(e)) {
                    break;
                }
            }
        }
    }
    let ev = c.events_since(mark);
    assert!(
        ev.iter().any(|e| hit(e)),
        "SETUP `/{command}`: no reply translating to `{key}` (top-level or \
         wrapped-failure shape):\n{}",
        fmt_events(&ev)
    );
}

/// The component id of `ominous_bottle_amplifier`.
fn amp_component() -> i32 {
    vanilla::component_id("ominous_bottle_amplifier")
}

/// Gives `minecraft:ominous_bottle[ominous_bottle_amplifier={amp}] 1` (or
/// the bare item when `amp` is `None`), refreshes the inventory and asserts
/// slot 36 holds the bottle with the expected amplifier component (an absent
/// component means the item default 0 — only valid for `amp == None`).
async fn give_bottle(b: &Backend, c: &Client, name: &str, amp: Option<i32>) {
    clear(b, c, name).await;
    let spec = match amp {
        Some(a) => format!("minecraft:ominous_bottle[ominous_bottle_amplifier={a}]"),
        None => "minecraft:ominous_bottle".to_string(),
    };
    cmd(
        b,
        c,
        &format!("give {name} {spec} 1"),
        "commands.give.success.single",
    )
    .await;
    b.refresh_inventory(c).await;
    let stack = {
        let st = c.st();
        st.inventory.get(36).cloned()
    };
    let Some(stack) = stack else {
        panic!("PRECONDITION: slot 36 is empty after the give ({spec})");
    };
    assert_eq!(
        stack.name(),
        "ominous_bottle",
        "PRECONDITION: slot 36 must hold the given bottle, got {}:\n{stack:?}",
        stack.name()
    );
    let got = stack
        .components
        .iter()
        .find(|(id, _)| *id == amp_component())
        .map(|(_, v)| v.clone());
    // Wire form: `ItemStack.OPTIONAL_STREAM_CODEC` encodes
    // `components.asPatch()` (`ItemStack.java:158-166`) — the PATCH-vs-
    // prototype delta only (`PatchedDataComponentMap.asPatch` :240-247), and
    // an entry EQUAL to the item's registered default is STRIPPED from the
    // patch (`isPatchSanitized` :45-66 + `set` :82-83). The default component
    // is `OminousBottleAmplifier(0)` (`Items.java:1968`), so an explicit
    // `[ominous_bottle_amplifier=0]` give syncs as an ABSENT component on any
    // backend; only non-default amps (1..=4) ride the wire. The component
    // READ at consumption uses the merged map (default 0 when absent), so the
    // effect packet — not the slot check — is the amp-0 contract.
    match (amp, got) {
        (Some(want), Some(Component::VarInt(v))) if v == want => {}
        // want 0 == the item default: the sanitized wire carries nothing.
        (Some(0), None) => {}
        (Some(0), Some(Component::VarInt(0))) => {}
        (Some(want), other) => {
            panic!("PRECONDITION: the synced amplifier component must be {want}, got {other:?}")
        }
        (None, None) => {}
        (None, Some(Component::VarInt(0))) => {}
        (None, Some(other)) => panic!(
            "PRECONDITION: a default bottle must carry no (or a 0) amplifier component, got {other:?}"
        ),
    }
}

/// The completion contract shared by every drink row: from the window events
/// (marked before the UseItem packet) assert the EntityEvent-9 tick and the
/// ordered, same-tick chain event9 → BAD_OMEN update → dispose sound, plus
/// the soundOnAdded row (exact position), the ABSENCE of any
/// `entity.generic.drink` sound in the whole window (the documented
/// observed-vs-source divergence — see the inline note), and the empty slot
/// after completion. Returns the completion tick.
async fn assert_completion(b: &Backend, c: &Client, mark: usize, amp: i32, row: &str) -> u64 {
    let me = c.entity();
    let bad_omen = vanilla::mob_effect("bad_omen");
    // Bounded wait for the completion signal. Under the frozen-server stock
    // driver the use-duration countdown decrements in REAL time (the entity
    // loop is not runs-gated and players are excluded from freezing —
    // TickRateManager:72-74), while the ENTITY-EVENT completion stamp is
    // game-time based: the observed interval is ~4-5 stepped ticks, not the
    // source-exact 32/33 (area doc revision 13 / ENT-edge_raid-04). The
    // field assertions anchor on the OBSERVED completion tick, so the
    // window only bounds the wait — see the module LIMITS notes.
    step_until(
        b,
        &c,
        mark,
        40,
        &format!("PRECONDITION: the bottle drink completes ({row})"),
        |ev| {
            ev.iter()
                .any(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 9 } if id == me))
        },
    )
    .await;
    let ev = c.events_since(mark);
    let ev9 = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 9 } if id == me))
        .unwrap();
    let t9 = ev[ev9].tick;
    let mut failures: Vec<String> = Vec::new();
    // The BAD_OMEN update: exactly one, at t9, (amp, 120000, flags 12).
    let updates = effect_updates(&ev, me, bad_omen);
    if updates.len() != 1 {
        failures.push(format!("{} bad_omen updates (expected 1)", updates.len()));
    } else {
        let (ut, uamp, udur, uflags) = updates[0];
        if ut != t9 {
            failures.push(format!("bad_omen update tick {ut} != completion tick {t9}"));
        }
        if uamp != amp {
            failures.push(format!("amplifier {uamp} != {amp} (component value)"));
        }
        if udur != 120_000 {
            failures.push(format!(
                "duration {udur} != 120000 (OminousBottleAmplifier.EFFECT_DURATION)"
            ));
        }
        if uflags != 12 {
            failures.push(format!(
                "flags {uflags} != 12 (ambient 0, visible 0, showIcon 1, blend 1)"
            ));
        }
    }
    // No removal of bad_omen inside the window (a clean ADD row).
    if !effect_removals(&ev, me, bad_omen).is_empty() {
        failures.push("a bad_omen removal arrived inside the drink window".into());
    }
    // The ordered sound chain at t9 — WITH ONE DOCUMENTED DIVERGENCE. unz
    // derives an `entity.generic.drink` sound (vol 0.5, pitch [0.9, 1.0),
    // PLAYERS) during use AND at completion (`ItemStack.onUseTick`
    // :1192-1197 → `Consumable.shouldEmitParticlesAndSounds` :121-127 →
    // `emitParticlesAndSounds` :96-119; and `Consumable.onConsume` :62 →
    // the same emitter). The RUNNING reference server sent ZERO
    // `entity.generic.drink` packets across the whole window in 3/3 observed
    // completions (full 32-tick use + completion, amps 0/2). The witness
    // asserts the running server (the parity bar): the drink sound must be
    // ABSENT everywhere in the window; the positional sound contract is
    // carried by the soundOnAdded row of the effect grant instead
    // (`MobEffect.onEffectAdded` :102-106 → `Entity.playSound` :1604-1608 at
    // the EXACT entity position).
    let hits = sound_hits(&ev);
    let drink_all: Vec<_> = hits_named(&hits, &["entity.generic.drink"])
        .into_iter()
        .cloned()
        .collect();
    if !drink_all.is_empty() {
        failures.push(format!(
            "{} entity.generic.drink sounds in the window (the running \
             reference server sends none — observed divergence from \
             Consumable.onConsume:62 / emitParticlesAndSounds:96-119): \
             ticks {:?}",
            drink_all.len(),
            drink_all.iter().map(|h| h.tick).collect::<Vec<_>>()
        ));
    }
    let dispose: Vec<_> = hits_named(&hits, &["item.ominous_bottle.dispose"])
        .into_iter()
        .filter(|h| h.tick == t9)
        .cloned()
        .collect();
    if dispose.len() != 1 {
        failures.push(format!(
            "{} ominous_bottle.dispose sounds at t9 (expected 1)",
            dispose.len()
        ));
    } else {
        let d = &dispose[0];
        if d.volume != 1.0 || d.pitch != 1.0 {
            failures.push(format!(
                "dispose sound volume/pitch ({}, {}) != (1.0, 1.0)",
                d.volume, d.pitch
            ));
        }
        if d.source != 7 {
            failures.push(format!("dispose source {} != 7 (PLAYERS)", d.source));
        }
        // PlaySoundConsumeEffect.apply (:27-30) plays at user.blockPosition()
        // and Level.playSound(BlockPos) (:364-366) adds +0.5 on EVERY axis
        // before the wire encoding ((coord * 8) as i32 — the 1/8-unit fixed
        // point of the ClientboundSoundPacket positions; observed [4, 516, 4]
        // for the (0.5, 64.0, 0.5) fixture player).
        let ppos = {
            let st = c.st();
            st.position
                .expect("PRECONDITION: client knows the player position")
        };
        let want_pos = [
            ((ppos[0].floor() + 0.5) * 8.0) as i32,
            ((ppos[1].floor() + 0.5) * 8.0) as i32,
            ((ppos[2].floor() + 0.5) * 8.0) as i32,
        ];
        if d.pos != Some(want_pos) {
            failures.push(format!(
                "dispose position {:?} != the player's block position + 0.5 \
                 per axis {:?}",
                d.pos, want_pos
            ));
        }
    }
    // The soundOnAdded row: exactly one event.mob_effect.bad_omen at t9 —
    // volume 1.0, pitch 1.0 (MobEffect.onEffectAdded :104 hard-codes both),
    // source PLAYERS, at the player's EXACT position (Entity.playSound :1606
    // passes getX/getY/getZ — no +0.5; observed [4, 512, 4]).
    let omen_sounds: Vec<_> = hits_named(&hits, &["event.mob_effect.bad_omen"])
        .into_iter()
        .filter(|h| h.tick == t9)
        .cloned()
        .collect();
    if omen_sounds.len() != 1 {
        failures.push(format!(
            "{} event.mob_effect.bad_omen sounds at t9 (expected 1 — the \
             soundOnAdded row of the effect grant)",
            omen_sounds.len()
        ));
    } else {
        let d = &omen_sounds[0];
        if d.volume != 1.0 || d.pitch != 1.0 {
            failures.push(format!(
                "soundOnAdded volume/pitch ({}, {}) != (1.0, 1.0)",
                d.volume, d.pitch
            ));
        }
        if d.source != 7 {
            failures.push(format!("soundOnAdded source {} != 7 (PLAYERS)", d.source));
        }
        let ppos = {
            let st = c.st();
            st.position
                .expect("PRECONDITION: client knows the player position")
        };
        let want_pos: [i32; 3] = [
            (ppos[0] * 8.0) as i32,
            (ppos[1] * 8.0) as i32,
            (ppos[2] * 8.0) as i32,
        ];
        if d.pos != Some(want_pos) {
            failures.push(format!(
                "soundOnAdded position {:?} != the player's exact position {:?}",
                d.pos, want_pos
            ));
        }
    }
    // Order inside the completion tick: event9 < effect < dispose (the
    // source order inside completeUsingItem/onConsume — the absent drink
    // sound drops out of the chain; divergence note above).
    let pos_of =
        |pred: &dyn Fn(&crate::vanilla_likeness::harness::Event) -> bool| ev.iter().position(pred);
    let i_effect = pos_of(&|e| {
        matches!(&e.pkt, Cb::UpdateMobEffect { id, effect, .. }
            if *id == me && *effect == bad_omen && e.tick == t9)
    });
    let i_dispose = pos_of(&|e| {
        matches!(&e.pkt, Cb::Sound { sound, inline, .. }
            if e.tick == t9 && sound_name_matches(*sound, inline, "item.ominous_bottle.dispose"))
    });
    match (Some(ev9), i_effect, i_dispose) {
        (Some(a), Some(bx), Some(d)) if a < bx && bx < d => {}
        (a, bx, d) => failures.push(format!(
            "completion order event9({ev9}) < effect({bx:?}) < dispose({d:?}) broken"
        )),
    }
    assert!(
        failures.is_empty(),
        "ominous bottle drink row {row} (completion tick {t9}):\n{}\n{}",
        failures.join("\n"),
        fmt_events(&ev)
    );
    t9
}

/// Resolves a sound field (registry id or inline name) against an expected
/// name, mirroring `edge_sounds_support`'s resolution.
fn sound_name_matches(sound: i32, inline: &Option<String>, want: &str) -> bool {
    match inline {
        Some(name) => name.trim_start_matches("minecraft:") == want,
        None => vanilla::sound_name(sound) == want,
    }
}

/// VANILLA: `OminousBottleAmplifier.onConsume` grants
/// `MobEffectInstance(BAD_OMEN, 120000, value, false, false, true)` for the
/// component value; the component is `ExtraCodecs.intRange(0, 4)` and the
/// item default is 0 (`Items.java:1968`). The completion chain order and
/// flags are derived in `assert_completion`.
/// PATH: survival player (no village needed) → `clear` inventory →
///   `give minecraft:ominous_bottle[ominous_bottle_amplifier=N] 1` →
///   inventory resync (component verified) → one UseItem (main hand) →
///   32-tick drink → completion.
/// EXPECT: for N = 0..=4: exactly one BAD_OMEN UpdateMobEffect at the
///   completion tick with (amp N, duration 120000, flags 12); the ordered
///   chain EntityEvent 9 → BAD_OMEN (+ its soundOnAdded
///   `event.mob_effect.bad_omen`, vol 1.0, pitch 1.0, source PLAYERS, at the
///   player's EXACT position) → OMINOUS_BOTTLE_DISPOSE (vol 1.0, pitch 1.0,
///   source PLAYERS, at the block position + 0.5 per axis —
///   `PlaySoundConsumeEffect` :27-30 + `Level.playSound(BlockPos)` :364-366);
///   ZERO `entity.generic.drink` sounds in the whole window (the running
///   server never sends them — the documented divergence, see
///   `assert_completion`); after completion slot 36 is EMPTY (survival:
///   `stack.consume(1)` shrinks the bottle).
/// WHY: the amplifier passes through from the component; 120000 is
///   `EFFECT_DURATION`; flags 12 = showIcon + blend bits (own-player ADD);
///   the order is the send order inside `completeUsingItem`/`onConsume`.
/// DETECTS: a wrong amplifier mapping (off-by-one, clamped to the raid omen
///   scale instead of the bottle value), a wrong duration (seconds vs ticks,
///   the 600-tick conversion duration), missing flag bits, a missing or
///   reordered sound/effect chain, the bottle not being consumed.
/// LIMITS: amps 1/3 share the same pass-through row and ARE included here
///   (the full 0..=4 matrix runs); the completion tick is observed, not
///   predicted (the serverbound pump boundary — `survival/eating.rs`
///   derives send+32 on SmolMC; the stock derivation adds the
///   `tickConnection`-after-levels order — the window absorbs ±1 and every
///   field anchors on the observed tick). Creative keeps the bottle
///   (`ItemStack.consume` :1178) — not witnessed here. The amp-0 SLOT check
///   accepts an absent component: the wire carries only the patch-vs-
///   prototype delta and an entry equal to the default (0) is stripped
///   (`PatchedDataComponentMap.isPatchSanitized` :45-66, `set` :82-83;
///   `ItemStack.java:164` encodes `asPatch()`); amps 1..=4 MUST ride the
///   wire (non-default). The amp-0 contract is the effect packet.
async fn sc_ominous_bottle_drink_applies_bad_omen_for_every_amplifier_0_to_4(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    for amp in 0..=4i32 {
        let row = format!("amp {amp}");
        give_bottle(b, &c, OP, Some(amp)).await;
        // Clean effect state so every row is a fresh ADD. The expected clear
        // reply differs by state: the first row has no Bad Omen (the vanilla
        // `ERROR_CLEAR_SPECIFIC_FAILED` key — `EffectCommands.java:31,112-126`
        // + `CommandResponseTracker.sendFeedback` NON_ZERO dispatch), later
        // rows clear the previous row's 120000-tick Bad Omen.
        let clear_key = if amp == 0 {
            "commands.effect.clear.specific.failed"
        } else {
            "commands.effect.clear.specific.success.single"
        };
        cmd_flex(b, &c, "effect clear @s minecraft:bad_omen", clear_key).await;
        let mark = c.mark();
        // ServerboundUseItem(hand=MAIN, sequence, yaw, pitch). The sequence
        // is a client-side counter (eating.rs sends a fixed 1; the server
        // does not gate on it) — kept increasing per row for clarity.
        c.send(out::use_item(0, amp + 1, 0.0, 0.0));
        let t9 = assert_completion(b, &c, mark, amp, &row).await;
        // Survival consumption: the slot is empty after the drink.
        b.refresh_inventory(&c).await;
        let left = {
            let st = c.st();
            st.inventory.get(36).cloned()
        };
        let empty = match &left {
            None => true,
            Some(s) => s.is_empty(),
        };
        assert!(
            empty,
            "PRECONDITION row {row}: slot 36 must be empty after drinking \
             (survival consumes the bottle), got {left:?} (tick {t9})"
        );
    }
    c.assert_healthy();
}

/// VANILLA: `Items.java:1968` registers `ominous_bottle` with the default
/// component `OminousBottleAmplifier(0)`; drinking applies BAD_OMEN amp 0.
/// PATH: survival player → `give minecraft:ominous_bottle 1` (no component
///   syntax) → resync → UseItem → completion.
/// EXPECT: the BAD_OMEN update carries (amp 0, duration 120000, flags 12)
///   and the ordered completion chain holds.
/// WHY: the item's registered default component value is 0.
/// DETECTS: a missing default component treated as amp 1+, a bottle that
///   cannot be drunk without an explicit component.
/// LIMITS: the default component is not necessarily SYNCHED (component sync
///   carries non-default deltas only) — the slot check accepts an absent
///   component; the effect packet is the assertion.
async fn sc_ominous_bottle_without_component_has_amplifier_zero(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    give_bottle(b, &c, OP, None).await;
    cmd_flex(
        b,
        &c,
        "effect clear @s minecraft:bad_omen",
        "commands.effect.clear.specific.failed",
    )
    .await;
    let mark = c.mark();
    c.send(out::use_item(0, 1, 0.0, 0.0));
    assert_completion(b, &c, mark, 0, "default component").await;
    c.assert_healthy();
}

/// VANILLA: the BAD_OMEN grant happens ONLY in `onConsume`
/// (`OminousBottleAmplifier.onConsume` via `Consumable.onConsume`); holding
/// the bottle without using it applies nothing.
/// PATH: survival player → give amp-2 bottle → resync (verified) → 60-tick
///   idle window → then drink (the positive sibling proving the channel).
/// EXPECT: in the idle window: NO bad_omen update and NO bad_omen removal
///   (the give's reply is the only traffic); after the UseItem: the amp-2
///   completion chain.
/// WHY: `startConsuming` is reached only from `Item.use`/`gameMode.useItem`
///   (the UseItem packet); an unused item never runs `onConsume`.
/// DETECTS: an effect applied on give/hold; a consumable chain that fires
///   without a use packet.
/// LIMITS: the 60-tick idle window is a bounded wait; the positive sibling
///   shares the server (clean effect state via `effect clear` before the
///   drink).
async fn sc_undrunk_ominous_bottle_applies_no_bad_omen_until_drunk(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    give_bottle(b, &c, OP, Some(2)).await;
    cmd_flex(
        b,
        &c,
        "effect clear @s minecraft:bad_omen",
        "commands.effect.clear.specific.failed",
    )
    .await;
    let me = c.entity();
    let bad_omen = vanilla::mob_effect("bad_omen");
    let mark = c.mark();
    step_window(b, &c, 60).await;
    let ev = c.events_since(mark);
    assert!(
        effect_updates(&ev, me, bad_omen).is_empty()
            && effect_removals(&ev, me, bad_omen).is_empty(),
        "an undrunk bottle applied or removed Bad Omen:\n{}",
        fmt_events(&ev)
    );
    // Positive sibling: the same bottle drunk now completes the chain.
    let m2 = c.mark();
    c.send(out::use_item(0, 1, 0.0, 0.0));
    assert_completion(b, &c, m2, 2, "undrunk-then-drunk").await;
    c.assert_healthy();
}

dual! {
    ominous_bottle_drink_applies_bad_omen_for_every_amplifier_0_to_4 / stock_ominous_bottle_drink_applies_bad_omen_for_every_amplifier_0_to_4 => sc_ominous_bottle_drink_applies_bad_omen_for_every_amplifier_0_to_4();
    ominous_bottle_without_component_has_amplifier_zero / stock_ominous_bottle_without_component_has_amplifier_zero => sc_ominous_bottle_without_component_has_amplifier_zero();
    undrunk_ominous_bottle_applies_no_bad_omen_until_drunk / stock_undrunk_ominous_bottle_applies_no_bad_omen_until_drunk => sc_undrunk_ominous_bottle_applies_no_bad_omen_until_drunk();
}
