//! EXT-7 D10 (T1): provider callback overhead harness — bounded `#[test]`
//! timing measurement of the extension funnels through the PUBLIC API only.
//!
//! No bench framework (criterion/divan) exists in this repo, so this is the
//! sanctioned bounded-timing-harness shape: explicit sample counts, warmup,
//! wall-clock deadline guard (partial results beat a hang), raw p50/p99 in
//! nanoseconds per call.
//!
//! Methodology: each funnel is measured twice — once with an EMPTY registry
//! (the disabled identity) and once POPULATED with registered providers —
//! and the per-arm delta isolates the registry + callback + audit cost,
//! because the engine work inside the funnel (validation, overlay prep,
//! emit) is byte-identical between arms. Absolute per-call cost is reported
//! too (timer overhead ~20-30 ns/call is included in BOTH arms equally).
//!
//! Arms:
//!   terrain: edit_world_batch with 0/1/4/8/16 Allow terrain providers
//!            (control-plane funnel, 4-edit Stone batch).
//!   command: invoke_command on (a) a name-only legacy registration
//!            (empty-provider path), (b) a provider-backed registration
//!            (CAP_COMMAND_PROVIDE, Allow), (c) a provider lacking the cap
//!            (capability-skip boundary path).
//!
//! NOT measured here (documented gaps, see .agent-state/agent/runs/
//! ext-bench/BENCHMARKS.md): TickObserver notify (the consult site is only
//! reachable inside the directory task; no public seam drives a bounded
//! pass without a full server+player, and adding one is out of scope),
//! ForkProvider/F13 (the fork framework is not present in this baseline),
//! terrain Deny/Rewrite short-circuit paths.
use smolmc_sessions::Service;
use smolmc_sessions::extensions::{
    CAP_COMMAND_PROVIDE, CAP_TERRAIN_INTERCEPT, CommandContext, CommandDecision, CommandProvider,
    ExtensionManifest, TerrainContext, TerrainDecision, TerrainProvider,
};
use smolmc_world::{Material, WorldHandle};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Explicit sample counts (bounded; whole-harness wall budget 60 s).
const SAMPLES: usize = 20_000;
const WARMUP: usize = 1_000;
/// Per-test wall-clock guard: break mid-loop and report PARTIAL if exceeded.
const BUDGET: Duration = Duration::from_secs(55);

struct AllowTerrain;
impl TerrainProvider for AllowTerrain {
    fn manifest(&self) -> &ExtensionManifest {
        Box::leak(Box::new(ExtensionManifest {
            name: "bench-terrain".into(),
            version: "1".into(),
            capabilities: CAP_TERRAIN_INTERCEPT,
        }))
    }
    fn on_terrain_submit(&self, _ctx: &TerrainContext<'_>) -> TerrainDecision<'_> {
        TerrainDecision::Allow
    }
}

struct AllowCommand;
impl CommandProvider for AllowCommand {
    fn manifest(&self) -> &ExtensionManifest {
        Box::leak(Box::new(ExtensionManifest {
            name: "bench-cmd".into(),
            version: "1".into(),
            capabilities: CAP_COMMAND_PROVIDE,
        }))
    }
    fn on_command(&self, _ctx: &CommandContext<'_>) -> CommandDecision<'_> {
        CommandDecision::Allow
    }
}

struct NoCapCommand;
impl CommandProvider for NoCapCommand {
    fn manifest(&self) -> &ExtensionManifest {
        Box::leak(Box::new(ExtensionManifest {
            name: "bench-cmd-nocap".into(),
            version: "1".into(),
            capabilities: 0,
        }))
    }
    fn on_command(&self, _ctx: &CommandContext<'_>) -> CommandDecision<'_> {
        CommandDecision::Allow
    }
}

fn manifest(name: &str, caps: u32) -> ExtensionManifest {
    ExtensionManifest {
        name: name.into(),
        version: "1".into(),
        capabilities: caps,
    }
}

/// Sort-index percentile matching BridgeBenchmark's convention
/// (`ceil(n*q)-1`), returned in nanoseconds per call.
fn percentile(sorted: &[u64], q: f64) -> u64 {
    sorted[((sorted.len() as f64 * q).ceil() as usize).saturating_sub(1)]
}

fn summarize(label: &str, mut ns: Vec<u64>, partial: bool) -> u64 {
    ns.sort_unstable();
    let mean = ns.iter().sum::<u64>() / ns.len() as u64;
    println!(
        "T1 {label} samples={} p50_ns={} p99_ns={} mean_ns={}{}",
        ns.len(),
        percentile(&ns, 0.50),
        percentile(&ns, 0.99),
        mean,
        if partial { " PARTIAL" } else { "" }
    );
    percentile(&ns, 0.50)
}

/// Time `f` over SAMPLES calls with warmup and a deadline guard.
fn timed<F>(label: &str, f: F) -> (Vec<u64>, bool)
where
    F: Fn(usize),
{
    let deadline = Instant::now() + BUDGET;
    for i in 0..WARMUP {
        f(i);
    }
    let mut ns = Vec::with_capacity(SAMPLES);
    let mut partial = false;
    for i in 0..SAMPLES {
        if Instant::now() > deadline {
            partial = true;
            break;
        }
        let t = Instant::now();
        f(i);
        ns.push(t.elapsed().as_nanos() as u64);
    }
    if partial {
        println!("T1 {label} budget exceeded at {} samples", ns.len());
    }
    (ns, partial)
}

fn terrain_batch(service: &Service, world: WorldHandle, i: usize) {
    // y=62 is the highest editable layer of a terrain-less bootstrap
    // template: the check band is `MIN_Y..SURFACE - 1` = -64..63, a
    // HALF-OPEN range, so y in -64..=62. Stone-on-stone is a constant
    // no-op payload across ALL arms, so the engine work inside the funnel
    // is identical between arms and the p50 delta isolates the registry +
    // callback + audit cost.
    let edits = [
        ([1 + i as i32 % 8, 62, 1], Material::Stone),
        ([9, 62, 1], Material::Stone),
        ([10, 62, 1], Material::Stone),
        ([11, 62, 1], Material::Stone),
    ];
    service
        .edit_world_batch(world, &edits)
        .expect("edit_world_batch");
}

fn invoke(service: &Service, command: &'static str, i: usize) {
    // Position varies only via the command string length gate; keep it fixed
    // so every call exercises the identical engine path.
    let _ = i;
    service
        .invoke_command(command)
        .expect("invoke_command must succeed");
}

#[test]
fn t1_terrain_provider_consult_overhead() {
    println!(
        "ENV os={} arch={} release={} samples={} warmup={}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        cfg!(debug_assertions) == false,
        SAMPLES,
        WARMUP
    );
    let service = Service::new().expect("service");
    let world = service.default_world().expect("world");

    let mut p50 = std::collections::HashMap::new();
    let mut live: Vec<smolmc_sessions::extensions::ExtensionId> = Vec::new();
    for (label, providers) in [
        ("terrain_empty", 0usize),
        ("terrain_p1", 1),
        ("terrain_p4", 4),
        ("terrain_p8", 8),
        ("terrain_p16", 16),
    ] {
        // Fresh registry state per arm: revoke everything registered for the
        // previous arm (each arm re-registers from zero providers).
        for id in live.drain(..) {
            service
                .unregister_terrain_provider(id)
                .expect("unregister previous arm");
        }
        for _ in 0..providers {
            live.push(
                service
                    .register_terrain_provider(
                        manifest("bench-terrain", CAP_TERRAIN_INTERCEPT),
                        Arc::new(AllowTerrain),
                    )
                    .expect("terrain provider registration"),
            );
        }
        assert_eq!(
            service.extension_diagnostics().providers,
            providers,
            "arm {label} must have exactly {providers} providers"
        );
        let (ns, partial) = timed(label, |i| terrain_batch(&service, world, i));
        p50.insert(label, summarize(label, ns, partial));
    }
    let empty = p50["terrain_empty"];
    for (label, delta) in [
        ("terrain_p1", p50["terrain_p1"]),
        ("terrain_p4", p50["terrain_p4"]),
        ("terrain_p8", p50["terrain_p8"]),
        ("terrain_p16", p50["terrain_p16"]),
    ] {
        println!(
            "T1 {label} delta_vs_empty_p50_ns={}",
            delta.saturating_sub(empty)
        );
    }
}

#[test]
fn t1_command_provider_consult_overhead() {
    let service = Service::new().expect("service");
    service.enable_control().expect("enable_control");

    // (a) legacy name-only registration: the empty-provider consult path.
    service
        .register_command(1, "benchbase")
        .expect("register name-only command");
    // (b) provider-backed, capability granted: the consult path.
    service
        .register_command_provider(
            1,
            "benchprov",
            manifest("bench-cmd", CAP_COMMAND_PROVIDE),
            Arc::new(AllowCommand),
        )
        .expect("register command provider");
    // (c) provider-backed WITHOUT the capability: boundary skip path.
    service
        .register_command_provider(
            1,
            "benchskip",
            manifest("bench-cmd-nocap", 0),
            Arc::new(NoCapCommand),
        )
        .expect("register no-cap command provider");

    let mut p50 = std::collections::HashMap::new();
    for (label, command) in [
        ("command_nameonly", "benchbase"),
        ("command_provider_allow", "benchprov"),
        ("command_provider_nocap_skip", "benchskip"),
    ] {
        let (ns, partial) = timed(label, |i| invoke(&service, command, i));
        p50.insert(label, summarize(label, ns, partial));
    }
    println!(
        "T1 command_provider_allow delta_vs_nameonly_p50_ns={}",
        p50["command_provider_allow"].saturating_sub(p50["command_nameonly"])
    );
    // The capability-skip arm must actually have skipped (counters prove the
    // boundary ran; fixtures-only would not establish that).
    let diag = service.command_diagnostics();
    // Only the two provider-backed arms consult; the name-only arm never
    // reaches the registry (byte-identical legacy path).
    assert_eq!(
        diag.counters.consulted,
        2 * (SAMPLES as u64 + WARMUP as u64)
    );
    assert_eq!(
        diag.counters.capability_skipped,
        SAMPLES as u64 + WARMUP as u64,
        "the no-cap arm must exercise the capability-skip boundary"
    );
}
