//! `entities::edge_sounds_variants` — deterministic sound-variant forcing
//! for the cow and pig registries, plus the variant-independent pig baby
//! sound set (Awaiting validation).
//!
//! `edge_sounds_matrix` proves membership/consistency for whatever variant a
//! summon draws. This file removes the RNG from the equation on the backends
//! that can honour it: `/data merge entity <cow|pig> {sound_variant:...}`
//! re-runs `readAdditionalSaveData` (`EntityDataAccessor.java:49`
//! `entity.load`) and `setSoundVariant` marks the synched index dirty, so
//! the variant becomes a known constant and EVERY sound id (ambient, hurt,
//! death) plus the metadata update itself become exactly assertable.
//!
//! Stock reachability: `/summon` NBT cannot pre-select the variant —
//! `SummonCommand.createEntity` loads the NBT first (`SummonCommand.java:62`)
//! and then calls `finalizeSpawn` (`:73`), which re-draws the variant via
//! `pickRandomSoundVariant` (`Cow.finalizeSpawn:79-84`,
//! `Pig.finalizeSpawn:334-337`), overwriting any NBT value. The merge runs
//! after the draw and nothing re-randomises afterwards.
//!
//! SmolMC status (documented masks, not omissions): entity selectors match
//! players only (`commands/selector.rs` header; ENT-edge_sync-02) so the
//! merge target fails with `argument.entity.notfound.entity` — a setup mask
//! — and SmolMC carries no sound-variant model at all (its cow/pig sounds
//! are the fixed classic ids), so even with a working selector the forced
//! ids could not be reached. The stock witnesses carry the contract.

use super::edge_sounds_support::*;
use super::edge_spawn_support::*;
use super::edge_sync_support::{cmd, data_packets, holder, pairing_data};
use crate::vanilla_likeness::harness::Client;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{MetaValue, out};

/// Summons with `{NoAI:1b}` (plus optional extra NBT) and returns the id.
async fn summon_plain(b: &Backend, c: &Client, kind: &str, pos: [f64; 3], nbt: &str) -> i32 {
    let full = if nbt.is_empty() {
        "{NoAI:1b}".to_string()
    } else {
        format!("{{NoAI:1b,{nbt}}}")
    };
    summon(b, c, kind, pos, &full).await.id
}

/// The pig sound-set id prefix per registry entry (`SoundEvents.java:2000-2010`:
/// the sets are built from `PigSoundVariants.SoundSet.getSoundEventIdentifier`
/// — classic = "pig", mini = "pig_mini", big = "pig_big").
fn pig_set_prefix(variant: &str) -> &'static str {
    match variant {
        "classic" => "pig",
        "mini" => "pig_mini",
        "big" => "pig_big",
        other => panic!("edge_sounds_variants: unknown pig sound variant {other}"),
    }
}

/// The cow sound-set id prefix per registry entry (`SoundEvents.java:1990-1998`
/// via `CowSoundVariants.SoundSet`: classic = "cow", moody = "cow_moody").
fn cow_set_prefix(variant: &str) -> &'static str {
    match variant {
        "classic" => "cow",
        "moody" => "cow_moody",
        other => panic!("edge_sounds_variants: unknown cow sound variant {other}"),
    }
}

/// VANILLA: `Cow.readAdditionalSaveData` reads `sound_variant`
/// (`ResourceKey.codec(Registries.COW_SOUND_VARIANT)`) and calls
/// `setSoundVariant`; `SynchedEntityData.set` marks index 19 dirty when the
/// value differs (`SynchedEntityData.java:64-76`); `ServerEntity` change
/// detection sends the dirty row. The forced variant then drives
/// `AbstractCow.getSoundSet()` for every subsequent sound: ambient/hurt/death
/// ids `"entity.cow_moody.*"` vs `"entity.cow.*"` (`SoundEvents.java:1990-1998`
/// via `CowSoundVariants.SoundSet`), volume 0.4 (`AbstractCow.getSoundVolume`),
/// source NEUTRAL, voice pitch (0.8, 1.2); the ambient id is exact because
/// the variant registry has exactly the two bootstrapped sets.
/// PATH: summon (random draw) -> read oracle -> `/data merge` to the OTHER
///   variant -> metadata update row -> ambient window -> punch -> sword kill.
/// EXPECT: after the merge, exactly one SetEntityData row pair
///   [(19, Holder(<forced>))]; every later cow sound id equals the forced
///   variant's id exactly; hurt/death volumes are 0.4.
/// WHY: the merge target is chosen as the variant DIFFERENT from the drawn
///   one, so the transition always changes the value (the dirty row is
///   guaranteed) and the post-merge variant is a known constant.
/// DETECTS: sound_variant ignored by `/data merge`; metadata index wrong or
///   not synced; sounds not following the variant; cow volume not 0.4.
/// LIMITS: stock witness carries the contract (SmolMC: selector mask + no
///   variant model — see the module header); the pre-merge ambient (if it
///   fires before the merge) is excluded by the post-merge mark, and the
///   1080-tick window covers the 1001-baseTick guarantee from the summon.
async fn scenario_cow_variant_forced_via_data_merge(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let mark0 = c.mark();
    let cow = summon_plain(b, &c, "cow", [3.33, 64.0, 0.5], "").await;
    b.quiet().await;
    let drawn = variant_from_events(&c, &c.events_since(mark0), "cow", cow);
    let forced = if drawn == "classic" {
        "moody"
    } else {
        "classic"
    };
    let prefix = cow_set_prefix(forced);

    let mark = c.mark();
    cmd(
        b,
        &c,
        &format!(
            "data merge entity @e[type=minecraft:cow,limit=1] {{sound_variant:\"minecraft:{forced}\"}}"
        ),
        "commands.data.entity.modified",
    )
    .await;
    b.tick(2).await;
    b.quiet().await;
    let rows: Vec<Vec<(u8, MetaValue)>> = data_packets(&c.events_since(mark), cow);
    let want_id = holder(&c, "cow_sound_variant", forced);
    let want = vec![vec![(19u8, MetaValue::Holder(want_id))]];
    assert_eq!(
        rows,
        want,
        "the merge to '{forced}' must send exactly the dirty sound-variant row \
         (index 19, holderRegistry id) and nothing else; drawn was '{drawn}':\n{}",
        fmt_events(&c.events_since(mark))
    );

    // Ambient window (1080 ticks >= the 1001-baseTick guarantee from the
    // summon); every post-merge ambient must be the forced variant's id.
    let aw = c.mark();
    for _ in 0..54 {
        b.tick_bulk(20).await;
    }
    b.quiet().await;
    let ev = c.events_since(aw);
    let ev_hits = sound_hits(&ev);
    let amb = hits_named(&ev_hits, sound_ids("cow", "ambient"));
    assert!(
        !amb.is_empty(),
        "no cow ambient within the 1080-tick post-merge window:\n{}",
        fmt_events(&ev)
    );
    let expect_ambient = format!("entity.{prefix}.ambient");
    let mut failures: Vec<String> = Vec::new();
    for h in &amb {
        if h.name != expect_ambient {
            failures.push(format!("ambient '{}' != forced {expect_ambient}", h.name));
        }
        if h.volume != 0.4 {
            failures.push(format!(
                "ambient volume {} != 0.4 (AbstractCow.getSoundVolume)",
                h.volume
            ));
        }
        if h.source != SRC_NEUTRAL {
            failures.push(format!("ambient source {} != 6 (NEUTRAL)", h.source));
        }
        if !voice_pitch_ok(h.pitch) {
            failures.push(format!("ambient pitch {} outside (0.8, 1.2)", h.pitch));
        }
    }

    // Hurt on the forced variant — bare hands FIRST (1 damage, always
    // survivable), Strength only afterwards so the kill hits cannot outrun
    // the hurt assertion with a one-shot death.
    let hm = c.mark();
    c.send_all(vec![out::attack(cow), out::client_tick_end()]);
    b.quiet().await;
    b.tick(3).await;
    let hev = c.events_since(hm);
    let hev_hits = sound_hits(&hev);
    let hurt = hits_named(&hev_hits, sound_ids("cow", "hurt"));
    let expect_hurt = format!("entity.{prefix}.hurt");
    if hurt.len() != 1 || hurt[0].name != expect_hurt {
        failures.push(format!(
            "hurt: expected exactly 1 '{expect_hurt}', got {:?}\n{}",
            sound_hits(&hev),
            fmt_events(&hev)
        ));
    } else if hurt[0].volume != 0.4 {
        failures.push(format!("hurt volume {} != 0.4", hurt[0].volume));
    }
    // Cooldown hygiene before the kill hits: a partial-damage hit (inside
    // the 20-tick `damageCooldownTime` window, `LivingEntity.java:1293-1307`)
    // that kills skips the death sound (`tookFullDamage` gate,
    // `LivingEntity.java:1331-1338`), so wait out the window first;
    // Strength then makes every kill hit exceed `last_damage` on SmolMC's
    // wall-clock-gated re-hit path (`accepts_damage`, `mobs.rs:289-294`).
    b.set_hotbar_slots(&c, OP, &[(0, "diamond_sword", 1)]).await;
    cmd(
        b,
        &c,
        "effect give @s minecraft:strength 120 9 true",
        "commands.effect.give.success.single",
    )
    .await;
    b.tick(11).await;
    let mut dead = false;
    for _ in 0..25 {
        if entity_events(&c.events_since(hm), cow)
            .iter()
            .any(|(_, e)| *e == 3)
        {
            dead = true;
            break;
        }
        c.send_all(vec![out::attack(cow), out::client_tick_end()]);
        b.quiet().await;
        b.tick(11).await;
    }
    b.quiet().await;
    let dev = c.events_since(hm);
    let dev_hits = sound_hits(&dev);
    let deaths = hits_named(&dev_hits, sound_ids("cow", "death"));
    let expect_death = format!("entity.{prefix}.death");
    if !dead {
        failures.push("the cow never died within 25 sword hits".to_string());
    }
    if deaths.len() != 1 || deaths[0].name != expect_death {
        failures.push(format!(
            "death: expected exactly 1 '{expect_death}', got {:?}\n{}",
            sound_hits(&dev),
            fmt_events(&dev)
        ));
    } else if deaths[0].volume != 0.4 {
        failures.push(format!("death volume {} != 0.4", deaths[0].volume));
    }
    assert!(
        failures.is_empty(),
        "forced cow variant '{forced}' rows:\n{}",
        failures.join("\n")
    );
    c.assert_healthy();
}

/// VANILLA: `Pig.readAdditionalSaveData` reads `sound_variant`
/// (`ResourceKey.codec(Registries.PIG_SOUND_VARIANT)`) into index 20; the
/// forced variant drives `Pig.getSoundSet()` (adult branch,
/// `Pig.java:304-306`): ambient/hurt/death ids from the drawn set
/// (`SoundEvents.java:2000-2010`: `entity.pig*.{ambient,hurt,death}`),
/// volume 1.0 (`LivingEntity.getSoundVolume`), source NEUTRAL, voice pitch
/// (0.8, 1.2). The baby set is variant-INDEPENDENT: `registerPigSoundVariants`
/// builds every variant's `babySounds` from the fixed `entity.baby_pig.*`
/// events (`SoundEvents.java:1257-1261`), and `Pig.getSoundSet` picks it
/// while `isBaby()`. The baby is summoned `{Age:-1,AgeLocked:1b}`: a plain
/// `Age:-1` is only a baby for ONE tick — `AgeableMob.aiStep:210-219` runs
/// `if (canAgeUp()) ++age` with `canAgeUp = isBaby && !isAgeLocked`
/// (`AgeableMob.java:225-227`) — while `AgeLocked:1b`
/// (`AgeableMob.readAdditionalSaveData:176-184`) pins it; `finalizeSpawn`
/// itself never overrides a summoned age (`AgeableMob.java:48-60`: the
/// `getGroupSize() > 0` gate, groupSize starts at 0).
/// PATH: summon adult pig -> oracle -> merge to a DIFFERENT variant ->
///   metadata row -> summon baby pig {Age:-1,AgeLocked:1b} (+ baby-flag
///   pairing evidence) -> shared 1080-tick ambient window ->
///   bare-hand punch both -> Strength + sword-kill both.
/// EXPECT: the merge sends exactly [(20, Holder(<forced>))]; the adult's
///   post-merge ambient/hurt/death ids equal the forced set exactly; the
///   baby's ambient/hurt/death ids equal `entity.baby_pig.*` exactly; no
///   non-forced adult ambient id appears in the window.
/// WHY: same forced-transition argument as the cow; the baby set needs no
///   forcing because all three variants share it.
/// DETECTS: pig variant ignored; baby set not selected for babies; adult ids
///   leaking into the baby (or vice versa); wrong source/volume.
/// LIMITS: stock witness carries the contract (SmolMC selector mask + no
///   variant model); the adult is merged BEFORE the baby is summoned so the
///   `limit=1` selector can only address the adult; the baby's ambient
///   guarantee (1001 baseTicks from its own summon) fits the shared 1080-tick
///   window because the baby is summoned ~10 ticks after the merge mark.
async fn scenario_pig_variant_and_baby_sound_set(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let mark0 = c.mark();
    let pig = summon_plain(b, &c, "pig", [3.33, 64.0, 0.5], "").await;
    b.quiet().await;
    let drawn = variant_from_events(&c, &c.events_since(mark0), "pig", pig);
    let forced = ["big", "mini", "classic"]
        .into_iter()
        .find(|v| *v != drawn)
        .expect("three-variant registry always has a different entry");
    let prefix = pig_set_prefix(forced);

    let mark = c.mark();
    cmd(
        b,
        &c,
        &format!(
            "data merge entity @e[type=minecraft:pig,limit=1] {{sound_variant:\"minecraft:{forced}\"}}"
        ),
        "commands.data.entity.modified",
    )
    .await;
    // Baby summoned AFTER the merge so `limit=1` above can only hit the
    // adult. `Age:-1` alone is NOT enough: `AgeableMob.aiStep:209-219`
    // ages babies up +1 per tick (`canAgeUp = isBaby && !isAgeLocked`),
    // so a plain Age:-1 pig is an adult again after ONE tick — `AgeLocked:1b`
    // (`AgeableMob.java:181`) pins the baby state for the whole window.
    let bmark = c.mark();
    let baby = summon_plain(b, &c, "pig", [-2.33, 64.0, 0.5], "Age:-1,AgeLocked:1b").await;
    b.tick(2).await;
    b.quiet().await;
    // Positive evidence the baby precondition was established BEFORE any
    // baby-sound assertion: the synched baby flag (index 16) pairs true.
    let baby_pair = pairing_data(&c.events_since(bmark), baby);
    let baby_flag = baby_pair
        .as_ref()
        .and_then(|rows| rows.iter().find(|(i, _)| *i == 16).map(|(_, v)| v.clone()));
    assert_eq!(
        baby_flag,
        Some(MetaValue::Bool(true)),
        "the {{Age:-1,AgeLocked:1b}} summon must pair the baby flag (index 16); \
         pairing was {baby_pair:?} — without it the baby sound rows below are \
         uninterpretable"
    );
    let rows: Vec<Vec<(u8, MetaValue)>> = data_packets(&c.events_since(mark), pig);
    let want_id = holder(&c, "pig_sound_variant", forced);
    let want = vec![vec![(20u8, MetaValue::Holder(want_id))]];
    assert_eq!(
        rows,
        want,
        "the merge to '{forced}' must send exactly the dirty sound-variant row \
         (index 20, holderRegistry id); drawn was '{drawn}':\n{}",
        fmt_events(&c.events_since(mark))
    );

    let aw = c.mark();
    for _ in 0..54 {
        b.tick_bulk(20).await;
    }
    b.quiet().await;
    let ev = c.events_since(aw);
    let hits = sound_hits(&ev);
    let mut failures: Vec<String> = Vec::new();

    let expect_ambient = format!("entity.{prefix}.ambient");
    let adult_ambient = hits_named(&hits, &[expect_ambient.as_str()]);
    if adult_ambient.is_empty() {
        failures.push(format!("no {expect_ambient} within the 1080-tick window"));
    }
    for h in &adult_ambient {
        if h.volume != 1.0 {
            failures.push(format!(
                "{expect_ambient} volume {} != 1.0 (LivingEntity.getSoundVolume)",
                h.volume
            ));
        }
        if h.source != SRC_NEUTRAL {
            failures.push(format!(
                "{expect_ambient} source {} != 6 (NEUTRAL)",
                h.source
            ));
        }
        if !voice_pitch_ok(h.pitch) {
            failures.push(format!(
                "{expect_ambient} pitch {} outside (0.8, 1.2)",
                h.pitch
            ));
        }
    }
    let baby_ambient = hits_named(&hits, &["entity.baby_pig.ambient"]);
    if baby_ambient.is_empty() {
        failures.push("no entity.baby_pig.ambient within the 1080-tick window".to_string());
    }
    // Negative: the two NON-forced adult ids must never appear (the baby is
    // not an adult; a backend mixing sets would leak them here).
    let others: Vec<&str> = [
        "entity.pig.ambient",
        "entity.pig_mini.ambient",
        "entity.pig_big.ambient",
    ]
    .into_iter()
    .filter(|n| *n != expect_ambient.as_str())
    .collect();
    let leaked = hits_named(&hits, &others);
    if !leaked.is_empty() {
        failures.push(format!(
            "non-forced adult ambient ids leaked into the window: {:?}",
            leaked.iter().map(|h| h.name.clone()).collect::<Vec<_>>()
        ));
    }

    // Punch both pigs BARE-HANDED first (1 damage, always survivable) so
    // the hurt assertion cannot be outrun by a one-shot death; the sword +
    // Strength come after (see the kill-loop note below).
    let hm = c.mark();
    c.send_all(vec![
        out::attack(pig),
        out::attack(baby),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick(3).await;
    let hev = c.events_since(hm);
    let hurt_hits = sound_hits(&hev);
    let adult_hurt = format!("entity.{prefix}.hurt");
    if hits_named(&hurt_hits, &[adult_hurt.as_str()]).is_empty() {
        failures.push(format!("no {adult_hurt} after the punch"));
    }
    if hits_named(&hurt_hits, &["entity.baby_pig.hurt"]).is_empty() {
        failures.push("no entity.baby_pig.hurt after the punch".to_string());
    }
    for h in hurt_hits.iter().filter(|h| h.name.ends_with(".hurt")) {
        if h.volume != 1.0 {
            failures.push(format!("{} hurt volume {} != 1.0", h.name, h.volume));
        }
        // Baby pigs use the baby getVoicePitch range (1.3, 1.7); adults
        // (0.8, 1.2) — `LivingEntity.java:2457-2459`.
        let ok = if h.name.starts_with("entity.baby_pig") {
            baby_voice_pitch_ok(h.pitch)
        } else {
            voice_pitch_ok(h.pitch)
        };
        if !ok {
            failures.push(format!(
                "{} hurt pitch {} outside its getVoicePitch range",
                h.name, h.pitch
            ));
        }
    }
    // Cooldown hygiene before the kill hits: a partial-damage hit (inside
    // the 20-tick `damageCooldownTime` window, `LivingEntity.java:1293-1307`)
    // that kills skips the death sound (`tookFullDamage` gate,
    // `LivingEntity.java:1331-1338`), so wait out the window first;
    // Strength then makes every kill hit exceed `last_damage` on SmolMC's
    // wall-clock-gated re-hit path (`accepts_damage`, `mobs.rs:289-294`).
    b.set_hotbar_slots(&c, OP, &[(0, "diamond_sword", 1)]).await;
    cmd(
        b,
        &c,
        "effect give @s minecraft:strength 120 9 true",
        "commands.effect.give.success.single",
    )
    .await;
    b.tick(11).await;
    let mut dead = [false, false];
    for _ in 0..25 {
        let evs = c.events_since(hm);
        dead[0] = entity_events(&evs, pig).iter().any(|(_, e)| *e == 3);
        dead[1] = entity_events(&evs, baby).iter().any(|(_, e)| *e == 3);
        if dead[0] && dead[1] {
            break;
        }
        let mut batch = Vec::new();
        if !dead[0] {
            batch.push(out::attack(pig));
        }
        if !dead[1] {
            batch.push(out::attack(baby));
        }
        batch.push(out::client_tick_end());
        c.send_all(batch);
        b.quiet().await;
        b.tick(11).await;
    }
    b.quiet().await;
    let dev = c.events_since(hm);
    let death_hits = sound_hits(&dev);
    let adult_death = format!("entity.{prefix}.death");
    let pd = hits_named(&death_hits, &[adult_death.as_str()]);
    let bd = hits_named(&death_hits, &["entity.baby_pig.death"]);
    if !dead[0] || pd.len() != 1 {
        failures.push(format!(
            "adult pig: event3={}; expected exactly 1 '{adult_death}', got {:?}",
            dead[0],
            hits_named(&death_hits, sound_ids("pig", "death"))
        ));
    }
    if !dead[1] || bd.len() != 1 {
        failures.push(format!(
            "baby pig: event3={}; expected exactly 1 entity.baby_pig.death, got {:?}",
            dead[1],
            hits_named(&death_hits, &["entity.baby_pig.death"])
        ));
    }
    assert!(
        failures.is_empty(),
        "forced pig variant '{forced}' + baby sound-set rows:\n{}",
        failures.join("\n")
    );
    c.assert_healthy();
}

dual! {
    cow_sound_variant_forced_via_data_merge_drives_every_sound_id => scenario_cow_variant_forced_via_data_merge();
    pig_sound_variant_forced_and_baby_pig_uses_the_baby_set => scenario_pig_variant_and_baby_sound_set();
}
