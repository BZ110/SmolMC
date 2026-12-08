//! Entity selector semantics: every common option, sort order, limits and
//! volume/distance boundaries (Awaiting validation).
//!
//! Oracle: `execute if entity <selector>` (`ExecuteCommand`
//! `createNumericConditionalHandler`): count > 0 → `commands.execute.conditional.pass_count`
//! [count]; 0 → execution error `commands.execute.conditional.fail`. Order is
//! observed through `tag <selector> add <t>` feedback
//! (`TagCommand` `commands.tag.add.success.single` [tag, entity display name]).
//!
//! Fixture: markers (`EntityTypes.MARKER`, sized 0×0, never ticked) summoned
//! by `/summon` at whole-number x/z, which `Vec3Argument` (centerCorrect)
//! shifts by +0.5: m2 (2.5, 64, 0.5) tags edge,a; m5 (5.5, 64, 0.5) tags
//! edge,b; m9 (9.5, 64, 0.5) tags edge,a,b. The executor stands at
//! (0.5, 64, 0.5), so the distances are exactly 2, 5 and 9.
use super::edge_cmds_support::*;
use crate::vanilla_likeness::harness::Client;
use crate::vanilla_likeness::harness::backend::Backend;

async fn markers(b: &Backend, a: &Client) {
    tp_self(b, a, 0.5, 64.0, 0.5).await;
    for (x, tags, name) in [
        (2, "\"edge\",\"a\"", "m2"),
        (5, "\"edge\",\"b\"", "m5"),
        (9, "\"edge\",\"a\",\"b\"", "m9"),
    ] {
        expect_key(
            b,
            a,
            &format!("summon minecraft:marker {x} 64 0 {{Tags:[{tags}],CustomName:\"{name}\"}}"),
            "commands.summon.success",
        )
        .await;
    }
}

async fn count(b: &Backend, a: &Client, sel: &str) -> Option<i64> {
    let cmd = format!("execute if entity {sel}");
    let mark = a.mark();
    a.send(crate::vanilla_likeness::harness::packets::out::chat_command(&cmd));
    wait_events(b, a, mark, 10, &format!("/{cmd} reply"), |ev| {
        !msgs(ev).is_empty()
    })
    .await;
    idle(b, 3).await;
    let texts = msgs(&a.events_since(mark));
    assert_eq!(
        texts.len(),
        1,
        "/{cmd}: one reply expected:\n{}",
        show(&texts)
    );
    match key_of(&texts[0]).as_deref() {
        Some("commands.execute.conditional.pass_count") => {
            assert!(
                !is_failure(&texts[0]),
                "/{cmd}: pass_count is a success message"
            );
            args_of(&texts[0]).first().and_then(int_arg)
        }
        Some("commands.execute.conditional.fail") if is_failure(&texts[0]) => None,
        other => panic!("/{cmd}: unexpected reply {other:?}: {:?}", texts[0].0),
    }
}

/// VANILLA: `EntitySelectorParser.getSelector` / `EntitySelector.findEntities`:
///   `distance` → `MinMaxBounds.Doubles.matchesSqr(distanceToSqr(pos))`
///   (inclusive both ends) plus an AABB prefilter; `x/y/z` replace the
///   origin; `dx/dy/dz` → `createAabb` (negative deltas extend below, +1 on
///   the max side) tested with `AABB.intersects`, which is strict
///   (`minX < other.maxX && maxX > other.minX`) so a zero-size marker on the
///   box's lower face is outside; `tag`/`name`/`type` with `!` invert;
///   `scores` needs an existing score in range; `limit` caps results;
///   `level`/`gamemode` only match players (`setIncludesEntities(false)`);
///   `x_rotation`/`y_rotation` wrap both bounds with `Mth.wrapDegrees`
///   and, when min > max, match `rot >= min || rot <= max`.
///   `@a/@p/@r` players (`limitToType(PLAYER)`), `@s` the executor,
///   `@n` nearest entity of any type.
/// EXPECT: each row's exact count (or the conditional failure).
/// DETECTS: exclusive distance bounds, inclusive AABB faces, ignored
///   inversion, scores matching missing values, limit ignored, wrong
///   rotation wrap, players-only options matching markers.
async fn selector_counts(b: &Backend) {
    let a = b.join("SelCount").await;
    op(b, &a).await;
    markers(b, &a).await;
    expect_key(
        b,
        &a,
        "scoreboard objectives add sc dummy",
        "commands.scoreboard.objectives.add.success",
    )
    .await;
    expect_key(
        b,
        &a,
        "scoreboard players set @e[tag=a] sc 5",
        "commands.scoreboard.players.set.success.multiple",
    )
    .await;
    let rows: &[(&str, Option<i64>)] = &[
        ("@e[tag=edge]", Some(3)),
        ("@e[tag=edge,distance=..2]", Some(1)),
        ("@e[tag=edge,distance=..1.99]", None),
        ("@e[tag=edge,distance=2..5]", Some(2)),
        ("@e[tag=edge,distance=5.01..]", Some(1)),
        ("@e[tag=edge,distance=9]", Some(1)),
        ("@e[tag=a]", Some(2)),
        ("@e[tag=a,tag=b]", Some(1)),
        ("@e[tag=edge,tag=!a]", Some(1)),
        ("@e[tag=edge,tag=!a,tag=!b]", None),
        ("@e[tag=edge,name=m5]", Some(1)),
        ("@e[tag=edge,name=!m5]", Some(2)),
        ("@e[tag=edge,name=!m5,name=!m9]", Some(1)),
        ("@e[tag=edge,limit=2]", Some(2)),
        ("@e[tag=edge,limit=5]", Some(3)),
        ("@e[tag=edge,sort=random,limit=1]", Some(1)),
        ("@e[tag=edge,type=marker]", Some(3)),
        ("@e[tag=edge,type=!marker]", None),
        ("@e[tag=edge,x=9,y=64,z=0,distance=..0.71]", Some(1)),
        ("@e[tag=edge,x=9,y=64,z=0,distance=..0.70]", None),
        ("@e[tag=edge,x=5,y=63,z=0,dx=0,dy=1,dz=0]", Some(1)),
        ("@e[tag=edge,x=5,y=64,z=0,dx=0,dy=0,dz=0]", None),
        ("@e[tag=edge,x=2,y=63,z=0,dx=7,dy=1,dz=0]", Some(3)),
        ("@e[tag=edge,x=3,y=63,z=0,dx=-1,dy=1,dz=0]", Some(1)),
        ("@e[tag=edge,scores={sc=5}]", Some(2)),
        ("@e[tag=edge,scores={sc=6..}]", None),
        ("@e[tag=edge,scores={sc=..4}]", None),
        ("@e[tag=edge,level=0]", None),
        ("@e[tag=edge,gamemode=survival]", None),
        ("@a", Some(1)),
        ("@p", Some(1)),
        ("@r", Some(1)),
        ("@s", Some(1)),
        ("@s[type=marker]", None),
        ("@s[type=player]", Some(1)),
        ("@e[type=player]", Some(1)),
        ("@a[gamemode=survival]", Some(1)),
        ("@a[gamemode=!survival]", None),
        ("@a[gamemode=!creative,gamemode=!spectator]", Some(1)),
        ("@a[level=0]", Some(1)),
        ("@a[level=1..]", None),
        ("@s[x_rotation=0,y_rotation=0]", Some(1)),
        ("@s[y_rotation=1..359]", None),
        ("@s[y_rotation=359..1]", Some(1)),
        ("@n[tag=edge]", Some(1)),
    ];
    let mut bad = Vec::new();
    for &(sel, want) in rows {
        let got = count(b, &a, sel).await;
        if got != want {
            bad.push(format!("{sel}: got {got:?}, want {want:?}"));
        }
    }
    assert!(
        bad.is_empty(),
        "selector count deviations:\n  {}",
        bad.join("\n  ")
    );
    a.assert_healthy();
}

/// VANILLA: `EntitySelectorParser.ORDER_NEAREST` / `ORDER_FURTHEST` sort
///   by `distanceToSqr(pos)` from the (possibly x/y/z-overridden) origin
///   before `sortAndLimit` takes `limit`; `@n` = nearest entity of any type
///   (`maxResults 1`, ORDER_NEAREST, includes entities); `TagCommand`
///   reports `commands.tag.add.success.single` [tag, display name] for one
///   changed entity, `.multiple` [tag, count] otherwise, and
///   `commands.tag.add.failed` (execution error) when nothing changed.
/// EXPECT: nearest → m2, furthest → m9, origin x=10 reverses both, @n → m2,
///   @n[tag=!a] → m5, nearest+limit=2 → multiple [n4, 2]; re-adding an
///   existing tag fails.
/// DETECTS: sorting from the executor instead of the x/y/z origin,
///   limit-before-sort, @n restricted to players.
async fn selector_order(b: &Backend) {
    let a = b.join("SelOrder").await;
    op(b, &a).await;
    markers(b, &a).await;
    let rows: &[(&str, &str, &str)] = &[
        ("@e[tag=edge,sort=nearest,limit=1]", "n1", "m2"),
        ("@e[tag=edge,sort=furthest,limit=1]", "f1", "m9"),
        ("@n[tag=edge]", "n2", "m2"),
        (
            "@e[tag=edge,x=10,y=64,z=0,sort=nearest,limit=1]",
            "n3",
            "m9",
        ),
        (
            "@e[tag=edge,x=10,y=64,z=0,sort=furthest,limit=1]",
            "f2",
            "m2",
        ),
        ("@n[tag=edge,tag=!a]", "n5", "m5"),
    ];
    let mut bad = Vec::new();
    for &(sel, tag, who) in rows {
        let t = expect_key(
            b,
            &a,
            &format!("tag {sel} add {tag}"),
            "commands.tag.add.success.single",
        )
        .await;
        let got: Vec<String> = args_of(&t).iter().map(flat).collect();
        if got != vec![tag.to_string(), who.to_string()] {
            bad.push(format!("{sel}: {got:?}, want [{tag}, {who}]"));
        }
    }
    let t = expect_key(
        b,
        &a,
        "tag @e[tag=edge,sort=nearest,limit=2] add n4",
        "commands.tag.add.success.multiple",
    )
    .await;
    let got: Vec<String> = args_of(&t).iter().map(flat).collect();
    if got != vec!["n4".to_string(), "2".to_string()] {
        bad.push(format!("nearest limit=2: {got:?}, want [n4, 2]"));
    }
    assert!(
        bad.is_empty(),
        "selector order deviations:\n  {}",
        bad.join("\n  ")
    );
    assert_eq!(
        count(b, &a, "@e[tag=n4,tag=!b]").await,
        Some(1),
        "n4 = {{m2, m5}}: m2 only lacks b"
    );
    exec_error(b, &a, "tag @e[tag=n1] add n1", "commands.tag.add.failed").await;
    a.assert_healthy();
}

dual! {
    selector_options_counts_and_boundaries => selector_counts();
    selector_sort_limit_and_nearest_entity_order => selector_order();
}
