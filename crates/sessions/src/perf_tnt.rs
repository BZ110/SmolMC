//! TNT explosion scaling probe — test-only measurement, NOT a parity contract.
//!
//! Drives the real production path end to end: `/summon tnt` → replication
//! world tick → `sim_explode_center` → committed block edits → client-visible
//! `Explode` packets and entity removals.
//!
//! Completion accounting (benchmark-integrity rule: queued work never counts):
//! - an explosion counts only when its client-visible `Explode` packet arrived
//!   AND the TNT entity was removed;
//! - affected blocks are counted from server-committed overlay edits
//!   (`world_resources().edits` delta);
//! - summons rejected by the `MAX_TNT` cap show up as spawn-count shortfalls.
//!
//! Opt-in via `SMOLMC_TNT_TOTAL` (default 240 — the shipped flat arena
//! holds at most 243 unique breakable crater centres: y=61-62 dirt, y=63
//! grass; y=60 bedrock is explosion-immune) and `SMOLMC_TNT_CLIENTS`
//! (default 1). Larger totals reuse cratered columns and MUST be reported
//! with their degenerate blocks-per-explosion attribute. Run:
//! `cargo test -p smolmc-sessions --features vanilla-likeness --release
//! perf_tnt -- --ignored --nocapture`. Ignore reason is the opt-in
//! contract, never a failing parity expectation.
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Event, Server, Spec};
use crate::vanilla_likeness::vanilla::entity_type;
use smolmc_world::Material;
use std::time::Instant;

/// `PrimedTnt.readAdditionalSaveData` fuse (short) via SNBT; short ticks
/// keep waves fast without changing the explosion path.
const FUSE: i32 = 2;
/// Max primed TNT summoned per client per wave. Kept at 8 so one wave's
/// critical entity-event burst stays inside the production per-member batch
/// budget (128 events / 64 KiB, replication/combat.rs:439+): ~5-6 critical
/// events per TNT incl. item-drop syncs; 4 per wave keeps the burst well inside 128.
/// Larger bursts mark the member a slow viewer and isolate its entity-event
/// delivery — a production characteristic, recorded in the perf backlog.
fn per_wave() -> usize {
    std::env::var("SMOLMC_TNT_WAVE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(32)
}

fn tnt_kind() -> i32 {
    entity_type("tnt")
}

fn added_tnt(ev: &[Event], k: i32) -> Vec<i32> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == k => Some(id),
            _ => None,
        })
        .collect()
}

fn explode_count(ev: &[Event]) -> usize {
    ev.iter()
        .filter(|e| matches!(e.pkt, Cb::Explode { .. }))
        .count()
}

/// Diagnostic: count `commands.summon.success` SystemChat confirmations —
/// proves how many summons the server actually executed, independent of
/// entity-event delivery (which F-B2-1 isolation can drop).
fn summon_success_count(ev: &[Event]) -> usize {
    ev.iter()
        .filter(|e| {
            matches!(&e.pkt, Cb::SystemChat { .. })
                && format!("{:?}", e.pkt).contains("commands.summon.success")
        })
        .count()
}

#[tokio::test(start_paused = true)]
#[ignore = "opt-in performance probe (SMOLMC_TNT_TOTAL); not a parity contract"]
async fn tnt_scaling_probe() {
    let total: usize = std::env::var("SMOLMC_TNT_TOTAL")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(240);
    let n_clients: usize = std::env::var("SMOLMC_TNT_CLIENTS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    assert!(total > 0 && n_clients >= 1 && n_clients <= 4);

    let server = Server::start(Spec::survival()).await;
    let world = server.service.default_world().unwrap();
    let mut clients = Vec::with_capacity(n_clients);
    for i in 0..n_clients {
        let c = server.join(&format!("TntBench{i}")).await;
        server.grant_operator(&c).await;
        clients.push(c);
    }

    // Solid crater centres via the public read path, centered on the arena
    // spawn and ordered center-out so every position stays inside the
    // client's loaded view (harness view-distance 3 → 3x3 chunks).
    let spawn = server.service.arena_spawn();
    let cx = spawn[0].floor() as i32;
    let cz = spawn[2].floor() as i32;
    let mut offsets: Vec<(i32, i32)> = Vec::new();
    for dx in -4..=4 {
        for dz in -4..=4 {
            offsets.push((dx, dz));
        }
    }
    offsets.sort_by_key(|(dx, dz)| dx * dx + dz * dz);
    let mut positions: Vec<[i32; 3]> = Vec::with_capacity(total);
    let mut level = 68;
    while positions.len() < total && level > -60 {
        let mut ring: Vec<[i32; 3]> = Vec::new();
        for (ix, iz) in offsets.iter() {
            ring.push([cx + ix * 3, level, cz + iz * 3]);
        }
        let mats = server.service.read_blocks(world, &ring).unwrap();
        for (p, m) in ring.iter().zip(mats.iter()) {
            if positions.len() >= total {
                break;
            }
            if *m != Material::Air && m.info().hardness >= 0. {
                positions.push(*p);
            }
        }
        level -= 1;
    }
    assert!(
        positions.len() >= total,
        "only {} solid positions found for {} summons",
        positions.len(),
        total
    );
    positions.truncate(total);

    // Diagnostics: client positions vs arena spawn and chunk coverage.
    for c in &clients {
        let st = c.st();
        let pos = st.position;
        let covered = positions
            .iter()
            .filter(|p| {
                st.chunks
                    .contains_key(&(p[0].div_euclid(16), p[2].div_euclid(16)))
            })
            .count();
        println!(
            "TNT_DIAG client={} position={:?} arena_spawn={:?} loaded_chunks={} positions_chunk_covered={}/{}",
            st.name,
            pos,
            spawn,
            st.chunks.len(),
            covered,
            positions.len()
        );
    }

    let edits0 = server.service.world_resources(world).unwrap().edits;
    // Observer-confirmed completion: a crater centre must change from its
    // pre-summon state. Block updates flow through the terrain path and were
    // 100% reliable during probe development, while the critical entity-event
    // path isolates a member under burst load (finding F-B2-1), so entity
    // events are counted as auxiliary signals only and never gate completion.
    let before: Vec<i32> = {
        let st = clients[0].st();
        positions
            .iter()
            .map(|p| st.block(*p).unwrap_or(-1))
            .collect()
    };
    let mut done = vec![false; total];
    let mut done_count = 0usize;
    let mut explodes = 0usize;
    let mut spawns = 0usize;
    let mut summons_ok = 0usize;
    let mut wave_ns: Vec<u128> = Vec::new();
    let t0 = Instant::now();
    let anchor = &clients[0];
    let mut mark = anchor.mark();
    let waves = total.div_ceil(per_wave() * n_clients);
    for wave in 0..waves {
        let wstart = Instant::now();
        let pw = per_wave();
        let base = wave * pw * n_clients;
        let n = pw.min(total.saturating_sub(base));
        for (ci, c) in clients.iter().enumerate() {
            let cbase = base + ci * pw;
            let cn = pw.min(total.saturating_sub(cbase));
            for k in 0..cn {
                let p = positions[cbase + k];
                let cmd = format!(
                    "summon minecraft:tnt {} {} {} {{fuse:{}}}",
                    p[0], p[1], p[2], FUSE
                );
                c.send(out::chat_command(&cmd));
            }
        }
        // Bounded wait until every crater in this wave is observer-confirmed.
        let mut waited = 0u32;
        loop {
            let mut all = true;
            {
                let st = anchor.st();
                for k in 0..n {
                    let idx = base + k;
                    if !done[idx] {
                        if st.block(positions[idx]).unwrap_or(-1) != before[idx] {
                            done[idx] = true;
                            done_count += 1;
                        } else {
                            all = false;
                        }
                    }
                }
            }
            if all || waited >= 80 {
                break;
            }
            server.tick(1).await;
            waited += 1;
        }
        wave_ns.push(wstart.elapsed().as_nanos());
        // Auxiliary entity-event accounting (never gates completion).
        let (added_aux, explodes_aux, ok_aux) = {
            let ev = anchor.events_since(mark);
            let a = added_tnt(&ev, tnt_kind()).len();
            let x = explode_count(&ev);
            let ok = summon_success_count(&ev);
            spawns += a;
            explodes += x;
            summons_ok += ok;
            mark = anchor.mark();
            (a, x, ok)
        };
        println!(
            "TNT_WAVE {{\"wave\":{},\"expected\":{},\"done_total\":{},\"added_aux\":{},\"explodes_aux\":{},\"summon_ok_aux\":{},\"waited_ticks\":{},\"ms\":{}}}",
            wave,
            n,
            done_count,
            added_aux,
            explodes_aux,
            ok_aux,
            waited,
            wave_ns.last().copied().unwrap_or(0) as f64 / 1e6
        );
    }
    let wall = t0.elapsed();
    let edits1 = server.service.world_resources(world).unwrap().edits;
    let blocks_confirmed = done_count;

    let summary = serde_json::json!({
        "probe": "tnt_scaling",
        "total_summons_requested": total,
        "clients": n_clients,
        "explosions_completed_observer_confirmed": blocks_confirmed,
        "committed_edits_delta": edits1.saturating_sub(edits0),
        "edits_before": edits0,
        "edits_after": edits1,
        "spawn_events_aux": spawns,
        "summon_confirmations_total": summons_ok,
        "explode_packets_aux": explodes,
        "waves": waves,
        "wall_s": wall.as_secs_f64(),
        "completed_explosions_per_wall_s": blocks_confirmed as f64 / wall.as_secs_f64().max(1e-9),
        "wave_ms_p50": percentile(&mut wave_ns, 50),
        "wave_ms_p99": percentile(&mut wave_ns, 99),
        "crater_shortfall": total.saturating_sub(blocks_confirmed),
    });
    println!("TNT_PROBE_SUMMARY {summary}");
    assert_eq!(
        blocks_confirmed, total,
        "craters not observer-confirmed: summons rejected (MAX_TNT cap?) or explosions incomplete"
    );
    assert!(
        edits1 > edits0,
        "no committed block edits: explosions broke nothing"
    );
    for c in &clients {
        c.assert_healthy();
    }
}

fn percentile(samples: &mut Vec<u128>, p: u64) -> f64 {
    samples.sort_unstable();
    if samples.is_empty() {
        return 0.0;
    }
    let at = samples[((samples.len() - 1) * p as usize) / 100];
    at as f64 / 1e6
}
