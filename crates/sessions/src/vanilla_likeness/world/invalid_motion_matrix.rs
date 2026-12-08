//! Packet-specific invalid floating-point branches. Awaiting independent validation.
use crate::vanilla_likeness::harness::{
    Spec,
    backend::Backend,
    packets::{Cb, out},
};
#[derive(Clone, Copy, Debug)]
enum Bad {
    Pos(usize),
    BothPos(usize),
    Rot(bool, f32),
    BothRot(bool, f32),
}
fn packet(c: Bad) -> Vec<u8> {
    match c {
        Bad::Pos(axis) | Bad::BothPos(axis) => {
            let mut p = [0.5, 64.0, 0.5];
            p[axis] = f64::NAN;
            if matches!(c, Bad::Pos(_)) {
                out::move_pos(p, true)
            } else {
                out::move_pos_rot(p, 0.0, 0.0, true)
            }
        }
        Bad::Rot(pitch, v) | Bad::BothRot(pitch, v) => {
            let (y, p) = if pitch { (0.0, v) } else { (v, 0.0) };
            if matches!(c, Bad::Rot(..)) {
                out::move_rot(y, p, true)
            } else {
                out::move_pos_rot([0.5, 64.0, 0.5], y, p, true)
            }
        }
    }
}
/// ServerGamePacketListenerImpl.containsInvalidValues checks NaN for position
/// coordinates (infinite position is separately clamped, NOT tested here),
/// and finite rotations, before position-budget and client-loaded checks.
/// Packet variants supply omitted fields as zero. A healthy finite control
/// precedes the single invalid packet. Expect exact Play disconnect and close.
async fn scenario(b: &Backend, name: &str, bad: Bad) {
    let a = b.join(name).await;
    b.freeze().await;
    b.quiet().await;
    a.send_all(vec![out::move_rot(15.0, 5.0, true), out::client_tick_end()]);
    b.quiet().await;
    b.tick(1).await;
    a.assert_healthy();
    let m = a.mark();
    a.send(packet(bad));
    b.quiet().await;
    b.until(&a, 3, "exact invalid movement disconnect", |st| {
        st.events[m..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::Disconnect { .. }))
    })
    .await;
    let reasons: Vec<_> = a
        .events_since(m)
        .into_iter()
        .filter_map(|e| match e.pkt {
            Cb::Disconnect { reason } => Some(reason.plain()),
            _ => None,
        })
        .collect();
    assert_eq!(
        reasons,
        ["multiplayer.disconnect.invalid_player_movement"],
        "exact invalid movement translation {bad:?}"
    );
    b.until(&a, 3, "connection closed after disconnect", |st| {
        st.closed.is_some()
    })
    .await;
    assert!(a.st().decode_errors.is_empty(), "decoder failure");
}
macro_rules! cases{($(($name:ident,$bad:expr)),* $(,)?)=>{const CASES:&[Bad]=&[$($bad),*];$(#[tokio::test(start_paused=true)]async fn $name(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,"MotionProbe",$bad).await;})*};}
// Existing session.rs has pos NaN X and rot +inf yaw; do not duplicate those.
cases! {(pos_nan_y,Bad::Pos(1)),(pos_nan_z,Bad::Pos(2)),(both_nan_x,Bad::BothPos(0)),(both_nan_y,Bad::BothPos(1)),(both_nan_z,Bad::BothPos(2)),
(rot_nan_yaw,Bad::Rot(false,f32::NAN)),(rot_nan_pitch,Bad::Rot(true,f32::NAN)),(rot_negative_inf_yaw,Bad::Rot(false,f32::NEG_INFINITY)),(rot_positive_inf_pitch,Bad::Rot(true,f32::INFINITY)),(rot_negative_inf_pitch,Bad::Rot(true,f32::NEG_INFINITY)),
(both_nan_yaw,Bad::BothRot(false,f32::NAN)),(both_nan_pitch,Bad::BothRot(true,f32::NAN)),(both_positive_inf_yaw,Bad::BothRot(false,f32::INFINITY)),(both_negative_inf_yaw,Bad::BothRot(false,f32::NEG_INFINITY)),(both_positive_inf_pitch,Bad::BothRot(true,f32::INFINITY)),(both_negative_inf_pitch,Bad::BothRot(true,f32::NEG_INFINITY))}
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn stock_all_invalid_motion() {
    let b = Backend::stock("smolmc-flat").await;
    for (i, &c) in CASES.iter().enumerate() {
        scenario(&b, &format!("Motion{i}"), c).await;
        eprintln!("stock invalid motion case {i} {c:?} PASS");
    }
}
