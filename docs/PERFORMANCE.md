# SmolMC release performance

The December 7, 2026 benchmark used an Apple M5 Pro with 64 GiB RAM and
macOS 27.0.1 arm64. The current working tree was built in Cargo's optimized
release profile with Rust 1.99.1 and the locked dependencies. Each workload
was repeated three times. The [measurement snapshot](performance/2026-12-07.json)
records every trial, the source fingerprint, and the measured executable hashes.

## Standalone server

The production release executable ran with default settings and a local
loopback listener. After five seconds idle, its median RSS was **10.7 MiB**,
with **one thread** in all three trials. The sampler showed no increase in CPU
time at its 0.01-second resolution. The release executable occupied **6.08 MiB**
on disk.

| Metric | Median of three trials | Range across trials |
| --- | ---: | ---: |
| Idle process RSS | 10.67 MiB | 10.61–10.69 MiB |
| TCP connect, status, ping and EOF | 0.554 ms | 0.486–0.587 ms |
| SIGTERM to exit with four incomplete connections open | 2.40 ms | 1.94–2.76 ms |

The status probe timed 100 successful exchanges per trial. The status row
aggregates the three trial medians. The longest individual exchange was
7.20 ms. The probe also verified idle-connection expiry and clean shutdown.
[Status probe](../scripts/measure_stage1.py)

## Encrypted Play fan-out

The release test harness used separate server and load-generator processes
on the same machine. Synthetic post-authentication clients sent movement and
yaw at 20 Hz, changed pose at 1 Hz, and exercised chat over encrypted and
compressed TCP. The server PID alone was sampled, for about eight seconds
after the clients joined. Each row reports medians across three trials.

| Synthetic clients | Worlds | Directed visibility edges | Position packets/s | Server RSS¹ | CPU² |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 128 | 1 | 16,256 | 304,526 | 27.94 MiB | 29.75% |
| 256 | 1 | 65,280 | **1,033,468** | 55.63 MiB | 87.89% |
| 256 | 16 | 3,840 | 75,077 | **32.11 MiB** | **21.09%** |

¹ Median of each trial's highest sampled RSS. ² Percent of one core.

The dense 256-client runs wrote **963,925–1,159,088 position packets/s**.
The counter records server output after flushing. One movement can generate a
position packet for each visible observer. With 16 independent worlds, the
same client count had **17× fewer visibility edges**, **76% lower median CPU**,
and **42% lower sampled RSS** than in one shared world. The distributed
workload has fewer recipients per movement, so it sends fewer packets.

| Workload | Sampled publish-to-write p99 upper bucket | Output flush p99 upper bucket |
| --- | ---: | ---: |
| 128 clients, 1 world | 65.536 ms | 8.192 ms |
| 256 clients, 1 world | 65.536–131.072 ms | 32.768–65.536 ms |
| 256 clients, 16 worlds | 65.536 ms | 2.048 ms |

The ranges show per-trial upper bucket bounds from the server-side timing
histograms. The Play probe measures local replication after authentication.
Public-network latency, client rendering, and login throughput are outside
that workload. All **nine** trials completed with zero early client closures,
slow-viewer events, protocol errors, or I/O errors. Connections, replicas,
visibility edges, and reserved frame bytes returned to zero at shutdown.
[Play probe](../scripts/measure_replication_short.py)

## Parked world lifecycle

The release lifecycle driver operates on the real `Service` with empty
instances of a shared terrain template. It holds each world count for three
seconds, then checks reset, destruction and repeated create/reset/destroy
cycles. Its sampled process includes the runtime and the benchmark's stdin
controller. The driver runs without a listener or clients.
[Lifecycle driver](../crates/sessions/examples/profile_m2b.rs)

| Empty parked worlds | Median process RSS | Median increase over zero |
| ---: | ---: | ---: |
| 0 | 10.02 MiB | 0.00 MiB |
| 100 | 10.03 MiB | 0.02 MiB |
| 1,000 | 10.50 MiB | 0.52 MiB |
| **4,096** | **11.91 MiB** | **1.92 MiB** |

At 4,096 parked worlds, sampled RSS ranged from 11.91 to 11.97 MiB. All
three runs recorded zero world-owned tasks, timers, and charged overlay bytes.
The three-second idle windows showed no CPU increase at 0.01-second sampler
resolution.

| Lifecycle operation | Median trial p50 | Median trial p99 |
| --- | ---: | ---: |
| Create in the final parked-world wave | 5.83 µs | 9.29 µs |
| Reset one of 4,096 empty worlds | 8.88 µs | 14.54 µs |

Each run also completed 10,000 create/reset/destroy cycles and verified zero
retained overlay charges after cleanup.

## Scale stress tests

These December 7, 2026 workloads ran on the same Apple M5 Pro host. The
512-client control uses the release probe with the shipped player caps. The
larger workloads use a separate release test executable built from a copy of
the source. Its patch raises the process-wide Play and transport limits and
raises the per-world player limit to 1,024. All connections use the existing
Play code and real encrypted and compressed TCP over loopback. The load
generators run in separate processes. The probe starts after authentication.
[Benchmark patch](performance/extreme-limits.patch)

| Workload | Concurrent Play clients | Worlds | Clients sending movement | Hold | Server RSS | CPU, one core | Position packets/s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Shipped player caps | 512 | 2 | 512 | 8.09 s | 97.4 MiB | 99.2% | **1,316,841** |
| Raised caps, dense stationary hold | **2,048** | **2** | 0 | 15.07 s | 694.5 MiB | 0.6% | 0 |
| Raised caps, distributed | **20,000** | **4,096** | 1,260 | 15.06 s | **1.32 GiB** | 61.5% | 93,520 |
| Raised caps, distributed with more movement | **20,000** | **4,096** | 5,004 | 15.07 s | 1.33 GiB | 89.3% | 17,884 |

The 1,260-moving-client run joined in **41.35 seconds**. Two loopback listeners
shared the same server process and world directory. The start and end samples
both recorded **20,000 active replicas and 78,080 directed visibility edges**.
The clients without movement continued to read Play packets and acknowledge
keep-alives. The server processed about **25,200 movement packets/s** and
wrote **1,408,626 position packets** during the hold.
The sampled server-side publish-to-write p99 bucket was **≤65.536 ms**
across 21,991 timing samples. Client closures, protocol errors, server
timeouts and slow-viewer events were zero. Connections, replicas, visibility
edges, and retained frame bytes drained to zero at shutdown.

Moving 5,004 clients raised the received movement rate to **99,689 packets/s**
and the publish-to-write p99 upper bucket to **131.072 ms** across 4,138
samples. The outbound position rate fell to **17,884/s** and published
replica updates fell from about **24,400/s** to **4,574/s**. All 20,000
connections still held, with zero early closures, protocol errors, timeouts,
or slow-viewer events. This is a throughput limit visible in the measured
workload.

The dense hold kept **1,024 clients in each world** and
**2,095,104 directed visibility edges**. Its clients answered keep-alives
while stationary. The first attempt reached 1,966 sampled replicas before
two server-side timeouts during joining. Reducing concurrent joins from
128 to 16 let the same Play deadlines hold for all 2,048 clients. The paced
join took **130.90 seconds** and the run completed with zero timeouts or
early closures.

### 20,000 parked worlds

In a separate release build with only the world-count cap raised, the
lifecycle driver held **20,000 empty worlds** for three seconds per trial.
Median process RSS was **17.77 MiB**, up **7.69 MiB** over the zero-world
phase. The process used two threads, including the benchmark's stdin
controller. Every trial measured **zero world-owned tasks, timers, and
charged overlay bytes**, followed by successful reset and destruction.
The 4,096-world cap continues to define the shipped configuration.
[World-limit patch](performance/extreme-world-limit.patch)

The [scale measurement snapshot](performance/2026-12-07-scale.json) records
the run conditions, server counters, executable hashes, and the incomplete
dense attempt alongside the completed runs.

### Reproduce the isolated Play probes

```sh
repo="$PWD"
mkdir -p "$repo/target"
scale_src="$(mktemp -d "$repo/target/smolmc-scale.XXXXXX")"
cp Cargo.toml Cargo.lock rust-toolchain.toml "$scale_src/"
rsync -a crates/ "$scale_src/crates/"
(
  cd "$scale_src"
  git apply "$repo/docs/performance/extreme-limits.patch"
  CARGO_TARGET_DIR="$scale_src/target" "$repo/scripts/cargo-local.sh" \
    test -p smolmc-sessions --lib --release --locked --offline --no-run
)

# Set probe to the exact executable printed by Cargo.
python3 scripts/measure_extreme_play.py --executable "$probe" \
  --output target/scale-dense --players 2048 --worlds 2 --workers 4 \
  --join-batch 4 --moving-every 0 --seconds 15 --join-timeout 300
python3 scripts/measure_extreme_play.py --executable "$probe" \
  --output target/scale-distributed --players 20000 --worlds 4096 --workers 12 \
  --moving-every 16 --seconds 15 --join-timeout 300
python3 scripts/measure_extreme_play.py --executable "$probe" \
  --output target/scale-distributed-busier --players 20000 --worlds 4096 --workers 12 \
  --moving-every 4 --seconds 15
```

For the lifecycle probe, start from a fresh copy as above. Apply
`extreme-world-limit.patch` by itself, then build and measure the example.

```sh
world_src="$(mktemp -d "$repo/target/smolmc-world-scale.XXXXXX")"
cp Cargo.toml Cargo.lock rust-toolchain.toml "$world_src/"
rsync -a crates/ "$world_src/crates/"
(
  cd "$world_src"
  git apply "$repo/docs/performance/extreme-world-limit.patch"
  CARGO_TARGET_DIR="$world_src/target" "$repo/scripts/cargo-local.sh" \
    build --release --locked --offline -p smolmc-sessions --example profile_m2b
)
for trial in 1 2 3; do
  python3 scripts/measure_m2b_worlds.py --binary "$world_src/target/release/examples/profile_m2b" \
    --empty-only --parked-target 20000 --seconds 3 \
    --output "target/scale-parked-$trial.json"
done
```

### All-client gameplay stress

In this probe, clients finish joining before a shared start signal. Every
load generator then sends position and yaw changes, swings, jump input
and vertical movement, crouch toggles, and mining start and finish packets.
Each client mines its own dirt block in a shared-template arena. The client
counts a confirmed break only after the server sends an air block update
for that assigned position. The report separately counts clients that
sent every action and clients that saw the break commit.
[All-client trial records](performance/2026-12-07-full-activity.json)

At **40,960 clients across 4,096 worlds**, every client sent the full action
set at a target movement rate of 1 Hz. The start and end snapshots showed
all 40,960 clients connected across the **55.38-second** window. The server
processed **29,982 movement packets/s**, and **132 clients** saw their
assigned block break. The full trial failed its cleanup gate after recording
**5,554 Play acknowledgement timeouts** following the end sample.

At **24,576 clients across 4,096 worlds**, the paced 2 Hz run held every
connection for **55.07 seconds** with zero early closures, protocol errors,
timeouts, or slow-viewer events. Inbound Play traffic was **89,503 packets/s**
including **49,082 movement packets/s**. Clients sent 24,576 swings, 24,576
mining starts, and 24,576 mining finishes. **3,885 clients (15.8%)**
observed their assigned block break. The server held **699.94 MiB** at the
sampled endpoints and used **169.0% of one core** across its threads. Its
sampled publish-to-write p99 upper bucket was **524.288 ms**. Connections,
replicas, visibility edges, and frame reservations drained to zero.

The initial 24,576-client trial joined all clients and then exceeded the
server's gameplay ingress queue under the 4 Hz movement and 1 Hz swing
workload. The end-of-window sample had 18,796 open connections and
5,780 server I/O errors. The 32,768-client automatic-port attempt hit
local TCP allocation errors after a sample of 32,048 active replicas.
These are separate limits in server gameplay processing and the local
load generator.

Explicit loopback source ports let the **65,536-client** attempt complete
every join in **105.35 seconds** across eight listeners in one server
process. The pre-activity snapshot showed all 65,536 live connections and
replicas, **983,040 directed visibility edges**, and **1.81 GiB RSS**.
After the 2 Hz activity phase began, the server logged Play acknowledgement
timeouts and missed the final sampling deadline. This run establishes the
observed connection peak. The full gameplay window remained incomplete.
The 49,152-client run also finished joining, then hit acknowledgement
timeouts during the 2 Hz phase. At 36,864 clients, the 2 Hz run started
with every client connected and ended its 55.70-second window with
30,461 active connections and 6,403 server timeouts.

Apply [the full-activity patch](performance/full-activity.patch) after
`extreme-limits.patch` in a fresh copy. Apply
[the paced-activity patch](performance/paced-activity.patch) next to
spread swings and mining over the measurement window and allocate explicit
loopback source ports. Rebuild the release sessions test executable as
shown above. The patches adjust the test ceiling and fixture. The main
checkout retains its production configuration.

```sh
# Set full_probe to the executable built with all three benchmark patches.
python3 scripts/measure_extreme_play.py --executable "$full_probe" \
  --output target/scale-all-24576 --players 24576 --worlds 4096 \
  --workers 12 --listeners 4 --source-ports --activity-hz 2 \
  --activity-spread 45 --seconds 55 --join-timeout 260
python3 scripts/measure_extreme_play.py --executable "$full_probe" \
  --output target/scale-all-40960 --players 40960 --worlds 4096 \
  --workers 16 --listeners 8 --source-ports --activity-hz 1 \
  --activity-spread 45 --seconds 55 --join-timeout 320
python3 scripts/measure_extreme_play.py --executable "$full_probe" \
  --output target/scale-all-65536 --players 65536 --worlds 4096 \
  --workers 16 --listeners 8 --source-ports --activity-hz 2 \
  --activity-spread 45 --seconds 55 --join-timeout 390
```

## Sustained reliability

The December 5 fixed M4B baseline ran an **8-hour Alpine arm64 Linux soak**
in QEMU. It completed **832 clean rounds** in 28,830.87 seconds with 16
synthetic clients per round, two rotating worlds and a pool of 800 reused
account identities. The cleanup and error counters stayed at zero in every
round, including protocol errors and slow-viewer events.

| Metric | Historical Linux soak |
| --- | ---: |
| Highest sampled active RSS | 16.88 MiB |
| First post-reset to last post-reset RSS | 14.12 → 14.58 MiB |
| Mean and maximum CPU | 2.94% / 5.59% of one core |

This soak used the fixed baseline recorded in the [Linux validation
report](12_VALIDATION.md#linux-m4b-soak). The December 7 rows above use the
newer macOS working-tree build.

## Reproduce

Use macOS arm64 for the `ps` sampling in the short probes. Run the workloads
sequentially to avoid the probes competing for CPU. The working tree used for
this snapshot is identified by the source fingerprint and binary hashes in
the [measurement snapshot](performance/2026-12-07.json).

```sh
export CARGO_TARGET_DIR="$PWD/target/readme-performance/build"
scripts/cargo-local.sh build --release --locked --offline -p smolmc-server
scripts/cargo-local.sh test --release --locked --offline -p smolmc-sessions --lib --no-run
scripts/cargo-local.sh build --release --locked --offline -p smolmc-sessions --example profile_m2b

# Use the sessions test executable printed by Cargo.
probe="$CARGO_TARGET_DIR/release/deps/smolmc_sessions-25c8a354cf1cdfd7"
for trial in 1 2 3; do
  python3 scripts/measure_stage1.py --binary "$CARGO_TARGET_DIR/release/smolmc" \
    --output "target/readme-performance/idle-$trial.json"
  python3 scripts/measure_replication_short.py --executable "$probe" --seconds 8 \
    --output "target/readme-performance/active-$trial.json"
done

python3 - <<'PY'
import os
import sys
from pathlib import Path
sys.path.insert(0, "scripts")
from measure_m2b_worlds import run

binary = Path(os.environ["CARGO_TARGET_DIR"]) / "release/examples/profile_m2b"
for trial in range(1, 4):
    output = Path(f"target/readme-performance/parked-{trial}")
    output.mkdir(parents=True, exist_ok=True)
    run(binary, output, 0, "independent", 3.0)
PY

python3 scripts/render_release_performance.py docs/performance/2026-12-07.json \
  docs/performance/overview.svg --activity docs/performance/2026-12-07-full-activity.json
```
