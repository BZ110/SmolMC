//! Diagnostic candidates for unresolved inherited stock-reference failures.
//! Do not replace the inherited contracts or imply independent approval.
use crate::vanilla_likeness::blocks::util::state_ticks;
use crate::vanilla_likeness::{
    combat::slot_damage,
    harness::{
        Client,
        backend::Backend,
        packets::{Cb, out},
        stock::Stock,
    },
    vanilla,
};

async fn assert_block(
    s: &Stock,
    c: &Client,
    p: [i32; 3],
    spec: &str,
    name: &str,
    props: &[(&str, &str)],
    context: &str,
) {
    let result = s
        .run(
            &format!(
                "execute if block {} {} {} minecraft:{spec}",
                p[0], p[1], p[2]
            ),
            "Test passed",
        )
        .await;
    eprintln!("{context}: {result}");
    s.quiet().await;
    assert_eq!(
        c.st().block(p),
        Some(vanilla::state(name, props)),
        "{context}: server/client state agreement"
    );
}

/// BasePressurePlateBlock.checkPressed schedules getPressedTime()=20;
/// LevelAccessor.createTick adds the delay to authoritative getGameTime().
/// Separate activation while frozen from packet arrival labels.
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn plate_authoritative_schedule() {
    let s = Stock::start("smolmc-flat").await;
    let a = s.join("PlateProbe").await;
    s.freeze().await;
    s.tp("PlateProbe", [0.5, 64.0, 0.5], None).await;
    let p = [-2, 64, 0];
    s.setblock([-2, 63, 0], "minecraft:stone").await;
    s.setblock(p, "minecraft:stone_pressure_plate[powered=false]")
        .await;
    s.step(1).await;
    assert_block(
        &s,
        &a,
        p,
        "stone_pressure_plate[powered=false]",
        "stone_pressure_plate",
        &[("powered", "false")],
        "PRECONDITION idle plate",
    )
    .await;
    let t = s.game_time().await;
    let mark = a.mark();
    a.send_all(vec![
        out::move_pos([-1.5, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    s.quiet().await;
    assert_block(
        &s,
        &a,
        p,
        "stone_pressure_plate[powered=true]",
        "stone_pressure_plate",
        &[("powered", "true")],
        "PRECONDITION activation during freeze",
    )
    .await;
    assert_eq!(
        s.game_time().await,
        t,
        "PRECONDITION activation game time unchanged"
    );
    a.send_all(vec![
        out::move_pos([0.5, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    s.quiet().await;
    let pos = s
        .run(
            "data get entity PlateProbe Pos",
            "has the following entity data:",
        )
        .await;
    eprintln!("PRECONDITION player moved off plate: {pos}");
    assert!(
        pos.ends_with("[0.5d, 64.0d, 0.5d]"),
        "PRECONDITION exact off-plate position: {pos}"
    );
    assert_eq!(s.game_time().await, t);
    s.step_bulk(19).await;
    assert_eq!(s.game_time().await, t + 19);
    assert_block(
        &s,
        &a,
        p,
        "stone_pressure_plate[powered=true]",
        "stone_pressure_plate",
        &[("powered", "true")],
        "plate still powered at +19",
    )
    .await;
    s.step(1).await;
    assert_eq!(s.game_time().await, t + 20);
    assert_block(
        &s,
        &a,
        p,
        "stone_pressure_plate[powered=false]",
        "stone_pressure_plate",
        &[("powered", "false")],
        "plate released at +20",
    )
    .await;
    eprintln!(
        "arrival labels: {:?}",
        state_ticks(&a.events_since(mark), p)
    );
    a.assert_healthy();
}

/// ObserverBlock.updateShape/startSignal schedules +2; tick toggles at +2 and +4.
/// CopperBulbBlock toggles lit only on rising edge. Explicitly gate on accepted
/// player placement and verify authoritative time rather than arrival labels.
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn observer_confirm_player_placement() {
    let s = Stock::start("smolmc-flat").await;
    let a = s.join("ObserverProbe").await;
    s.freeze().await;
    s.tp("ObserverProbe", [0.5, 64.0, 0.5], None).await;
    let p = [2, 64, 0];
    let obs = [3, 64, 0];
    let bulb = [4, 64, 0];
    s.setblock([2, 63, 0], "minecraft:stone").await;
    s.setblock(p, "minecraft:air").await;
    s.setblock(obs, "minecraft:observer[facing=west,powered=false]")
        .await;
    s.setblock(bulb, "minecraft:copper_bulb[lit=false,powered=false]")
        .await;
    s.clear("ObserverProbe").await;
    s.give("ObserverProbe", "minecraft:stone", 1).await;
    s.step(4).await;
    // The bulb may have seen a setup pulse. Reset it, then require idle baseline.
    s.setblock(bulb, "minecraft:copper_bulb[lit=false,powered=false]")
        .await;
    s.quiet().await;
    assert_block(&s, &a, p, "air", "air", &[], "PRECONDITION target empty").await;
    assert_block(
        &s,
        &a,
        obs,
        "observer[facing=west,powered=false]",
        "observer",
        &[("facing", "west"), ("powered", "false")],
        "PRECONDITION observer idle",
    )
    .await;
    assert_block(
        &s,
        &a,
        bulb,
        "copper_bulb[lit=false,powered=false]",
        "copper_bulb",
        &[("lit", "false"), ("powered", "false")],
        "PRECONDITION bulb idle",
    )
    .await;
    {
        let st = a.st();
        assert_eq!(
            (st.inventory[36].name(), st.inventory[36].count),
            ("stone", 1),
            "PRECONDITION held stone"
        );
    }
    let t = s.game_time().await;
    let mark = a.mark();
    a.send(out::use_item_on(
        0,
        [2, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    s.quiet().await;
    assert_block(
        &s,
        &a,
        p,
        "stone",
        "stone",
        &[],
        "PRECONDITION actual placement accepted",
    )
    .await;
    assert_eq!(
        s.game_time().await,
        t,
        "PRECONDITION placement during freeze"
    );
    for (step, powered, lit) in [(1, false, false), (1, true, true), (2, false, true)] {
        s.step(step).await;
        let power = if powered { "true" } else { "false" };
        let light = if lit { "true" } else { "false" };
        let now = s.game_time().await;
        eprintln!(
            "observer elapsed={} events={:?}",
            now - t,
            state_ticks(&a.events_since(mark), obs)
        );
        assert_block(
            &s,
            &a,
            obs,
            &format!("observer[facing=west,powered={power}]"),
            "observer",
            &[("facing", "west"), ("powered", power)],
            "observer pulse",
        )
        .await;
        assert_block(
            &s,
            &a,
            bulb,
            &format!("copper_bulb[lit={light},powered={power}]"),
            "copper_bulb",
            &[("lit", light), ("powered", power)],
            "bulb state",
        )
        .await;
    }
    a.assert_healthy();
}

/// FishingHook.retrieve checks authoritative onGround, not a cached packet.
/// FishingRodItem.use damages the selected stack. Query authoritative selected
/// item, then explicitly refresh inventory to separate missing packets from wear.
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn fishing_ground_and_authoritative_rod_damage() {
    let b = Backend::stock("smolmc-flat").await;
    let Backend::Stock(s) = &b else {
        unreachable!()
    };
    let a = b.join("FishProbe").await;
    b.freeze().await;
    b.set_hotbar0(&a, "FishProbe", Some(("fishing_rod", 1)))
        .await;
    b.move_player(&a, "FishProbe", [-10.5, 64.0, 0.5], Some((0.0, 80.0)))
        .await;
    assert_eq!(a.st().inventory[36].name(), "fishing_rod");
    assert_eq!(slot_damage(&a, 36), Some(0));
    let mark = a.mark();
    a.send(out::use_item(0, 1, 0.0, 80.0));
    s.step(1).await;
    let hook = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("fishing_bobber") => {
                Some(id)
            }
            _ => None,
        })
        .expect("PRECONDITION hook spawned");
    // Earlier diagnostic stopped on the packet flag, which stock contradicted.
    // Poll authoritative state for each frozen world step instead; record
    // packet/model disagreement without treating it as retrieval behavior.
    let mut grounded = false;
    for step in 0..=20 {
        let ground = s
            .run(
                "data get entity @e[type=minecraft:fishing_bobber,limit=1] OnGround",
                "has the following entity data:",
            )
            .await;
        let model = a.st().entities.get(&hook).map(|e| e.on_ground);
        eprintln!("ground probe step={step} model={model:?}: {ground}");
        if ground.ends_with("1b") {
            grounded = true;
            break;
        }
        if step < 20 {
            s.step(1).await;
        }
    }
    assert!(
        grounded,
        "PRECONDITION authoritative grounded hook within 20 steps"
    );
    let t = s.game_time().await;
    a.send(out::use_item(0, 2, 0.0, 80.0));
    s.quiet().await;
    assert_eq!(
        s.game_time().await,
        t,
        "PRECONDITION retrieval during freeze"
    );
    assert!(
        !a.st().entities.contains_key(&hook),
        "PRECONDITION exact hook removed"
    );
    let selected = s
        .run(
            "data get entity FishProbe SelectedItem",
            "has the following entity data:",
        )
        .await;
    eprintln!(
        "authoritative selected stack: {selected}; immediate client wear: {:?}",
        slot_damage(&a, 36)
    );
    b.refresh_inventory(&a).await;
    eprintln!("refreshed client wear: {:?}", slot_damage(&a, 36));
    assert!(
        selected.contains("\"minecraft:damage\": 2"),
        "authoritative grounded wear: {selected}"
    );
    assert_eq!(slot_damage(&a, 36), Some(2), "refreshed grounded rod wear");
    a.assert_healthy();
}

/// Replay the inherited observer setup with no fixture correction; sample the
/// authoritative state without asserting that an unexpected result is a pass.
/// Failure at the explicit placement or idle gate localizes the earlier pulse
/// assertion. No alteration to the approved inherited scenario.
#[tokio::test]
#[ignore = "needs live stock 26.3"]
async fn observer_inherited_setup_preconditions() {
    let b = Backend::stock("smolmc-flat").await;
    let Backend::Stock(s) = &b else {
        unreachable!()
    };
    let a = b.join("Actor").await;
    b.freeze().await;
    b.move_player(&a, "Actor", [0.5, 64.0, 0.5], None).await;
    let p = [2, 64, 0];
    let obs = [3, 64, 0];
    let bulb = [4, 64, 0];
    b.set_block(p, "air", &[]).await;
    b.set_block(obs, "observer", &[("facing", "west"), ("powered", "false")])
        .await;
    b.set_block(
        bulb,
        "copper_bulb",
        &[("lit", "false"), ("powered", "false")],
    )
    .await;
    b.set_hotbar0(&a, "Actor", Some(("stone", 1))).await;
    b.tick(2).await;
    let support = a.st().block([2, 63, 0]);
    let held = a.st().inventory[36].clone();
    let t = s.game_time().await;
    let mark = a.mark();
    let idle = s
        .run(
            "execute if block 3 64 0 minecraft:observer[facing=west,powered=false]",
            "Test ",
        )
        .await;
    let unlit = s
        .run(
            "execute if block 4 64 0 minecraft:copper_bulb[lit=false,powered=false]",
            "Test ",
        )
        .await;
    eprintln!(
        "inherited setup support={support:?} held={held:?} idle={idle} unlit={unlit} time={t}"
    );
    a.send(out::use_item_on(
        0,
        [2, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    b.quiet().await;
    let placement = s
        .run("execute if block 2 64 0 minecraft:stone", "Test ")
        .await;
    let mut observed = Vec::new();
    for step in [1, 1, 2] {
        b.tick(step).await;
        let now = s.game_time().await;
        let power = s
            .run(
                "execute if block 3 64 0 minecraft:observer[powered=true]",
                "Test ",
            )
            .await;
        let light = s
            .run(
                "execute if block 4 64 0 minecraft:copper_bulb[lit=true]",
                "Test ",
            )
            .await;
        let wire = a.st().block(obs);
        eprintln!(
            "inherited elapsed={} power={power} light={light} wire={wire:?}",
            now - t
        );
        observed.push((
            now - t,
            power.contains("Test passed"),
            light.contains("Test passed"),
        ));
    }
    eprintln!(
        "inherited placement={placement}; observer arrivals={:?}; bulb arrivals={:?}",
        state_ticks(&a.events_since(mark), obs),
        state_ticks(&a.events_since(mark), bulb)
    );
    assert!(
        idle.contains("Test passed") && unlit.contains("Test passed"),
        "PRECONDITION inherited idle baseline: {idle}; {unlit}"
    );
    assert!(
        placement.contains("Test passed"),
        "PRECONDITION inherited placement accepted: {placement}"
    );
    assert_eq!(
        observed,
        vec![(1, false, false), (2, true, true), (4, false, true)],
        "authoritative inherited setup pulse"
    );
    a.assert_healthy();
}
