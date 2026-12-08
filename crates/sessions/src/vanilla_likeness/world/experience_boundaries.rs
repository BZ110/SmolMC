//! XP within-level limits, rollback, and level arithmetic. Awaiting validation.
use crate::vanilla_likeness::harness::{
    Client, Spec,
    backend::Backend,
    codec::{Nbt, Text},
    packets::{Cb, out},
};
fn needed(level: i32) -> i32 {
    if level >= 30 {
        112 + (level - 30) * 9
    } else if level >= 15 {
        37 + (level - 15) * 5
    } else {
        7 + level * 2
    }
}
async fn command(b: &Backend, a: &Client, cmd: &str, key: &str, failed: bool) -> Text {
    let m = a.mark();
    a.send(out::chat_command(cmd));
    let matches = |t: &Text| {
        if failed {
            t.plain() == key
        } else {
            t.translate_key() == Some(key)
        }
    };
    b.until(a, 5, &format!("/{cmd} -> {key}"), |st| {
        st.events[m..]
            .iter()
            .any(|e| matches!(&e.pkt,Cb::SystemChat{text,..} if matches(text)))
    })
    .await;
    a.events_since(m)
        .into_iter()
        .find_map(|e| match e.pkt {
            Cb::SystemChat { text, .. } if matches(&text) => Some(text),
            _ => None,
        })
        .unwrap()
}
async fn query(b: &Backend, a: &Client, kind: &str, expected: i32) {
    let t = command(
        b,
        a,
        &format!("xp query XpBoundary {kind}"),
        &format!("commands.experience.query.{kind}"),
        false,
    )
    .await;
    let Some(Nbt::List(args)) = t.0.get("with") else {
        panic!("XP query args: {t:?}")
    };
    assert_eq!(args.len(), 2);
    assert_eq!(Text(args[0].clone()).plain(), "XpBoundary");
    assert_eq!(
        args[1].get("").unwrap_or(&args[1]),
        &Nbt::Int(expected),
        "XP exact query {kind}"
    );
}
async fn op(b: &Backend, a: &Client, verb: &str, amount: i32, kind: &str) {
    command(
        b,
        a,
        &format!("xp {verb} XpBoundary {amount} {kind}"),
        &format!("commands.experience.{verb}.{kind}.success.single"),
        false,
    )
    .await;
}
async fn xp(b: &Backend, a: &Client, level: i32, total: i32, progress: f32) {
    // Last observed packet and exact query jointly validate state. A command
    // that changes nothing need not send a new experience packet.
    b.tick(2).await;
    let ev = a.events_since(0);
    let actual = ev
        .iter()
        .rev()
        .find_map(|e| match e.pkt {
            Cb::Experience {
                level,
                total,
                progress,
            } => Some((level, total, progress)),
            _ => None,
        })
        .expect("PRECONDITION experience packet");
    assert_eq!(
        (actual.0, actual.1),
        (level, total),
        "experience level and total"
    );
    assert!(
        (actual.2 - progress).abs() < 1e-6,
        "experience progress expected {progress}, got {}",
        actual.2
    );
    query(b, a, "levels", level).await;
    query(
        b,
        a,
        "points",
        (progress * needed(level) as f32).floor() as i32,
    )
    .await;
}
#[derive(Clone, Copy)]
enum Branch {
    Upper,
    Subtract,
    LevelClamp,
}
/// ExperienceCommand.Type POINTS setter rejects amount >= getXpNeededForNextLevel.
/// Player.giveExperiencePoints performs f32 carry/borrow, total clamp; levels
/// subtraction below zero resets progress and total. ServerPlayer setters
/// do not themselves alter total experience. Explicit fresh state for each case.
async fn scenario(b: &Backend, a: &Client, level: i32, branch: Branch) {
    op(b, a, "set", 0, "levels").await;
    op(b, a, "set", 0, "points").await;
    op(b, a, "add", -1, "levels").await;
    op(b, a, "set", level, "levels").await;
    xp(b, a, level, 0, 0.0).await;
    match branch {
        Branch::Upper => {
            let lim = needed(level);
            let progress = (lim - 1) as f32 / lim as f32;
            op(b, a, "set", lim - 1, "points").await;
            xp(b, a, level, 0, progress).await;
            command(
                b,
                a,
                &format!("xp set XpBoundary {lim} points"),
                "commands.experience.set.points.invalid",
                true,
            )
            .await;
            xp(b, a, level, 0, progress).await;
            // Source uses f32 carry; if an exactly-boundary sum rounds below
            // one, it remains at the current level (do not force ideal math).
            let sum = progress + 1.0 / lim as f32;
            op(b, a, "add", 1, "points").await;
            if sum >= 1.0 {
                xp(
                    b,
                    a,
                    level + 1,
                    1,
                    (sum - 1.0) * lim as f32 / needed(level + 1) as f32,
                )
                .await;
            } else {
                xp(b, a, level, 1, sum).await;
            }
        }
        Branch::Subtract => {
            op(b, a, "add", -1, "points").await;
            let prior = (level - 1).max(0);
            let p = if level == 0 {
                0.0
            } else {
                1.0 + (-1.0 / needed(level) as f32 * needed(level) as f32) / needed(prior) as f32
            };
            xp(b, a, prior, 0, p).await;
        }
        Branch::LevelClamp => {
            let lim = needed(level);
            op(b, a, "set", 1, "points").await;
            xp(b, a, level, 0, 1.0 / lim as f32).await;
            op(b, a, "add", -level - 1, "levels").await;
            xp(b, a, 0, 0, 0.0).await;
        }
    }
    a.assert_healthy();
}
async fn setup(b: &Backend) -> Client {
    let a = b.join("XpBoundary").await;
    match b {
        Backend::SmolMc(s) => s.grant_operator(&a).await,
        Backend::Stock(s) => {
            s.op("XpBoundary").await;
            s.quiet().await;
        }
    }
    a
}
macro_rules! cases{($(($name:ident,$level:literal,$branch:ident)),* $(,)?)=>{const CASES:&[(i32,Branch)]=&[$(($level,Branch::$branch)),*];$(#[tokio::test(start_paused=true)]async fn $name(){let b=Backend::smolmc(Spec::survival()).await;let a=setup(&b).await;scenario(&b,&a,$level,Branch::$branch).await;})*};}
cases! {(upper_0,0,Upper),(upper_1,1,Upper),(upper_14,14,Upper),(upper_15,15,Upper),(upper_16,16,Upper),(upper_29,29,Upper),(upper_30,30,Upper),(upper_31,31,Upper),(upper_100,100,Upper),
(subtract_0,0,Subtract),(subtract_1,1,Subtract),(subtract_14,14,Subtract),(subtract_15,15,Subtract),(subtract_16,16,Subtract),(subtract_29,29,Subtract),(subtract_30,30,Subtract),(subtract_31,31,Subtract),(subtract_100,100,Subtract),
(clamp_0,0,LevelClamp),(clamp_1,1,LevelClamp),(clamp_14,14,LevelClamp),(clamp_15,15,LevelClamp),(clamp_16,16,LevelClamp),(clamp_29,29,LevelClamp),(clamp_30,30,LevelClamp),(clamp_31,31,LevelClamp),(clamp_100,100,LevelClamp)}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_all_boundaries() {
    let b = Backend::stock("smolmc-flat").await;
    let a = setup(&b).await;
    b.freeze().await;
    for (i, &(level, branch)) in CASES.iter().enumerate() {
        eprintln!("XP case {i} level={level}");
        scenario(&b, &a, level, branch).await;
        eprintln!("XP case {i} PASS");
    }
}
