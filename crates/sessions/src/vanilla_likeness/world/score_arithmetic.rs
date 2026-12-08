//! Source-derived scoreboard arithmetic matrix; Awaiting independent validation.
use crate::vanilla_likeness::harness::{
    Client, Spec,
    backend::Backend,
    codec::{Nbt, Text},
    packets::{Cb, out},
};
#[derive(Clone, Copy, Debug)]
struct Case {
    op: &'static str,
    lhs: i32,
    rhs: i32,
    expected: Option<i32>,
    source: i32,
}
fn feedback_matches(text: &Text, key: &str) -> bool {
    // CommandSourceStack.sendFailure wraps the actual translation in a red
    // empty parent component. Require the exact flattened error key, not a
    // substring or arbitrary failure. Success keys remain root matches.
    if key == "arguments.operation.div0" {
        text.plain() == key
    } else {
        text.translate_key() == Some(key)
    }
}
async fn command(b: &Backend, a: &Client, cmd: &str, key: &str) -> Text {
    let mark = a.mark();
    a.send(out::chat_command(cmd));
    b.until(a, 5, &format!("command /{cmd} -> {key}"), |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(&e.pkt,Cb::SystemChat{text,..} if feedback_matches(text,key)))
    })
    .await;
    a.events_since(mark)
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::SystemChat { text, .. } if feedback_matches(text, key) => Some(text.clone()),
            _ => None,
        })
        .unwrap()
}
async fn query(b: &Backend, a: &Client, who: &str, expected: i32) {
    let t = command(
        b,
        a,
        &format!("scoreboard players get {who} calc"),
        "commands.scoreboard.players.get.success",
    )
    .await;
    let Some(Nbt::List(args)) = t.0.get("with") else {
        panic!("score query missing arguments: {t:?}")
    };
    assert_eq!(args.len(), 3, "score query arity: {t:?}");
    assert_eq!(Text(args[0].clone()).plain(), who, "score query holder");
    let numeric = args[1].get("").unwrap_or(&args[1]);
    assert_eq!(numeric, &Nbt::Int(expected), "score query {who}: {t:?}");
}
async fn setup(b: &Backend, a: &Client) {
    match b {
        Backend::SmolMc(s) => s.grant_operator(a).await,
        Backend::Stock(s) => {
            s.op("MathTester").await;
            s.quiet().await;
        }
    }
    command(
        b,
        a,
        "scoreboard objectives add calc dummy",
        "commands.scoreboard.objectives.add.success",
    )
    .await;
}
/// VANILLA: commands/arguments/OperationArgument.java getSimpleOperation and
/// getOperation (swap); util/Mth.java floorDiv/floorMod; ScoreboardCommand.java
/// performOperation, getScore. Java int arithmetic wraps modulo 2^32.
/// EXPECT: exact result, unchanged source except swap; zero divisor emits
/// arguments.operation.div0 and preserves both scores.
/// DETECTS: truncation, wrong signed modulus, saturation, reversed operands,
/// accidental source mutation or writes on division failure.
/// LIMITS: single target/source, freshly set scores verified before operation.
async fn scenario(b: &Backend, a: &Client, c: Case) {
    // setScore uses the default NON_ZERO tracker, unlike performOperation (ANY).
    // A single zero-valued target therefore produces the multiple/0 feedback.
    for (holder, value) in [("L", c.lhs), ("R", c.rhs)] {
        let key = if value == 0 {
            "commands.scoreboard.players.set.success.multiple"
        } else {
            "commands.scoreboard.players.set.success.single"
        };
        command(
            b,
            a,
            &format!("scoreboard players set {holder} calc {value}"),
            key,
        )
        .await;
    }
    query(b, a, "L", c.lhs).await;
    query(b, a, "R", c.rhs).await;
    let key = if c.expected.is_some() {
        "commands.scoreboard.players.operation.success.single"
    } else {
        "arguments.operation.div0"
    };
    command(
        b,
        a,
        &format!("scoreboard players operation L calc {} R calc", c.op),
        key,
    )
    .await;
    query(b, a, "L", c.expected.unwrap_or(c.lhs)).await;
    query(b, a, "R", c.source).await;
    a.assert_healthy();
}
macro_rules! cases {($($name:ident:$op:literal,$l:expr,$r:expr,$e:expr,$s:expr;)+)=>{
    const CASES:&[Case]=&[$(Case{op:$op,lhs:$l,rhs:$r,expected:$e,source:$s}),+];
    $(#[tokio::test(start_paused=true)] async fn $name(){let b=Backend::smolmc(Spec::survival()).await;let a=b.join("MathTester").await;setup(&b,&a).await;scenario(&b,&a,Case{op:$op,lhs:$l,rhs:$r,expected:$e,source:$s}).await;})+
};}
cases! {
    assign_negative:"=",4,-7,Some(-7),-7;
    add_overflow:"+=",2147483647,1,Some(-2147483648),1;
    add_underflow:"+=",-2147483648,-1,Some(2147483647),-1;
    subtract_underflow:"-=",-2147483648,1,Some(2147483647),1;
    subtract_negative:"-=",4,-7,Some(11),-7;
    multiply_overflow:"*=",2147483647,2,Some(-2),2;
    multiply_negative:"*=",-9,7,Some(-63),7;
    multiply_zero:"*=",-9,0,Some(0),0;
    divide_pp:"/=",7,3,Some(2),3;
    divide_np:"/=",-7,3,Some(-3),3;
    divide_pn:"/=",7,-3,Some(-3),-3;
    divide_nn:"/=",-7,-3,Some(2),-3;
    divide_min_overflow:"/=",-2147483648,-1,Some(-2147483648),-1;
    divide_zero:"/=",7,0,None,0;
    divide_zero_n:"/=",-7,0,None,0;
    mod_pp:"%=",7,3,Some(1),3;
    mod_np:"%=",-7,3,Some(2),3;
    mod_pn:"%=",7,-3,Some(-2),-3;
    mod_nn:"%=",-7,-3,Some(-1),-3;
    mod_min:"%=",-2147483648,-1,Some(0),-1;
    mod_zero:"%=",7,0,None,0;
    min_negative:"<",4,-7,Some(-7),-7;
    min_noop:"<",-7,4,Some(-7),4;
    max_negative:">",-7,4,Some(4),4;
    max_noop:">",4,-7,Some(4),-7;
    swap_signed:"><",-7,4,Some(4),-7;
    swap_equal:"><",7,7,Some(7),7;
    swap_extremes:"><",-2147483648,2147483647,Some(2147483647),-2147483648;
}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_arithmetic_matrix() {
    let b = Backend::stock("smolmc-flat").await;
    let a = b.join("MathTester").await;
    b.freeze().await;
    setup(&b, &a).await;
    for &c in CASES {
        eprintln!("stock case {c:?}");
        scenario(&b, &a, c).await;
        eprintln!("stock case PASS {c:?}");
    }
}
