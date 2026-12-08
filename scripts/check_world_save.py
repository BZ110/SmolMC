#!/usr/bin/env python3
"""Exercise the release server, signal-triggered checkpoints and restart recovery."""

import argparse
from contextlib import closing, contextmanager
import hashlib
import json
from pathlib import Path
import platform
import signal
import struct
import subprocess
import tempfile
import time

from check_m2c_faults import Client, text


def make_region(world, material="minecraft:stone"):
    def tag(kind, name, payload):
        return bytes([kind]) + text(name) + payload

    def palette(kind, value):
        return tag(9, "palette", struct.pack(">Bi", kind, 1) + value) + b"\0"

    section = (
        tag(1, "Y", b"\x03")
        + tag(10, "block_states", palette(10, tag(8, "Name", text(material)) + b"\0"))
        + tag(10, "biomes", palette(8, text("minecraft:plains")))
        + b"\0"
    )
    chunk = (
        b"\x0a\0\0"
        + tag(3, "DataVersion", struct.pack(">i", 5023))
        + tag(3, "xPos", bytes(4))
        + tag(3, "zPos", bytes(4))
        + tag(8, "Status", text("minecraft:full"))
        + tag(9, "sections", struct.pack(">Bi", 10, 1) + section)
        + b"\0"
    )
    location = b"\0\0\x02\x01" + bytes(8192 - 4)
    body = struct.pack(">IB", len(chunk) + 1, 3) + chunk
    region = world / "region" / "r.0.0.mca"
    region.parent.mkdir(parents=True, exist_ok=True)
    region.write_bytes(location + body.ljust(4096, b"\0"))
    return region


def wait_log(process, log, marker):
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        for row in log.read_text().splitlines():
            if marker in row:
                return row
        if process.poll() is not None:
            break
        time.sleep(0.005)
    raise AssertionError(f"missing {marker!r} in server log:\n{log.read_text()}")


@contextmanager
def running(command, directory):
    ipc = directory / "ipc"
    log = directory / "server.log"
    directory.mkdir()
    started = time.perf_counter()
    with log.open("w") as output:
        process = subprocess.Popen(
            [*command, "--bridge-dir", str(ipc), "--bridge-access", "control"], stderr=output
        )
        try:
            wait_log(process, log, "ready address=")
            ready_ms = (time.perf_counter() - started) * 1000
            with closing(Client(ipc, minor=2)) as client:
                status, world = client.request(1)
                assert status == 0
                yield process, log, client, world, ready_ms
        finally:
            if process.poll() is None:
                process.terminate()
                try:
                    assert process.wait(timeout=10) == 0, log.read_text()
                finally:
                    if process.poll() is None:
                        process.kill()
                        process.wait()


def edit(client, world, entries):
    payload = world + struct.pack(">H", len(entries))
    payload += b"".join(struct.pack(">iiii", *pos, state) for pos, state in entries)
    assert client.request(23, payload)[0] == 0


def read(client, world, positions):
    payload = world + struct.pack(">H", len(positions))
    payload += b"".join(struct.pack(">iii", *pos) for pos in positions)
    status, reply = client.request(22, payload)
    assert status == 0
    count, *states = struct.unpack(">H" + "i" * len(positions), reply)
    assert count == len(positions)
    return states


def rss_kib(process):
    return int(subprocess.check_output(["ps", "-o", "rss=", "-p", str(process.pid)]).strip())


def refuse(command, message):
    rejected = subprocess.run(command, capture_output=True, text=True, timeout=10)
    assert rejected.returncode != 0 and message in rejected.stderr, rejected.stderr
    assert "ready address=" not in rejected.stderr, rejected.stderr


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/release/smolmc"))
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="smc-save-") as temp:
        root = Path(temp)
        source = root / "source"
        region = make_region(source)
        original = region.read_bytes()
        save_dir = root / "checkpoints"
        checkpoint = save_dir / "world.smol"
        base_command = [
            str(args.binary.resolve()), "--bind", "127.0.0.1:0", "--import-world",
            str(source), "--import-bounds", "0,48,0,16,96,16", "--world-profile", "build",
        ]
        command = [*base_command, "--world-save", str(save_dir)]
        positions = [(x, y, z) for x in range(8) for y in range(64, 72) for z in range(8)]
        edited = [1] * len(positions)
        profile = {"host": platform.platform(), "edits": len(positions)}

        with running(base_command, root / "ephemeral") as run:
            process, _, client, world, elapsed = run
            assert read(client, world, positions) == [0] * len(positions)
            profile.update(ephemeral_ready_ms=elapsed, ephemeral_rss_kib=rss_kib(process))

        with running(command, root / "first") as run:
            process, log, client, world, _ = run
            refuse(command, "world save writer lock")
            profile["enabled_rss_before_edit_kib"] = rss_kib(process)
            edit(client, world, [(pos, 1) for pos in positions])
            assert read(client, world, positions) == edited
            started = time.perf_counter()
            process.send_signal(signal.SIGUSR1)
            profile["save_log"] = wait_log(process, log, "world_save status=saved")
            profile["save_observed_ms"] = (time.perf_counter() - started) * 1000
            committed = checkpoint.read_bytes()
            profile["checkpoint_bytes"] = len(committed)

            # Model a write interrupted before rename, with an actual abrupt process exit.
            edit(client, world, [(positions[0], 0)])
            (save_dir / ".world.next").write_bytes(committed[: len(committed) // 2])
            process.kill()
            assert process.wait(timeout=5) == -signal.SIGKILL
            assert checkpoint.read_bytes() == committed

        with running(command, root / "restarted") as run:
            process, log, client, world, elapsed = run
            assert read(client, world, positions) == edited
            profile.update(restored_ready_ms=elapsed, restored_rss_kib=rss_kib(process))
            edit(client, world, [(positions[0], 0)])
            process.send_signal(signal.SIGUSR1)
            wait_log(process, log, "world_save status=saved")
            assert checkpoint.read_bytes() != committed
            assert not (save_dir / ".world.next").exists()

        with running(command, root / "saved-replacement") as run:
            _, _, client, world, _ = run
            assert read(client, world, positions) == [0, *edited[1:]]

        with running(base_command, root / "after-rollback") as run:
            _, _, client, world, _ = run
            assert read(client, world, positions) == [0] * len(positions)

        chest_position = (10, 64, 8)
        storage_command = [*command, "--storage-chest", "10,64,8", "--inventory-policy", "items-keep"]
        assert checkpoint.read_bytes().startswith(b"SMOLWS01")
        with running(storage_command, root / "chest-upgrade") as run:
            process, log, client, world, _ = run
            profile["storage_rss_kib"] = rss_kib(process)
            assert read(client, world, [chest_position, *positions]) == [5544, 0, *edited[1:]]
            assert client.request(23, world + struct.pack(">Hiiii", 1, *chest_position, 0))[0] == 8
            process.send_signal(signal.SIGUSR1)
            profile["storage_save_log"] = wait_log(process, log, "world_save status=saved")
        assert checkpoint.read_bytes().startswith(b"SMOLWS02")
        profile["storage_checkpoint_bytes"] = checkpoint.stat().st_size
        refuse(command, "checkpoint requires its configured --storage-chest")
        refuse([*storage_command, "--storage-chest", "11,64,8"], "storage chest position differs")
        with running(storage_command, root / "chest-restored") as run:
            _, _, client, world, _ = run
            assert read(client, world, [chest_position, *positions]) == [5544, 0, *edited[1:]]

        furnace_position = (10, 64, 11)
        furnace_command = [*storage_command, "--furnace", "10,64,11"]
        with running(furnace_command, root / "furnace-upgrade") as run:
            process, log, client, world, _ = run
            profile["furnace_rss_kib"] = rss_kib(process)
            assert read(client, world, [chest_position, furnace_position]) == [5544, 6884]
            assert client.request(23, world + struct.pack(">Hiiii", 1, *furnace_position, 0))[0] == 8
            process.send_signal(signal.SIGUSR1)
            profile["furnace_save_log"] = wait_log(process, log, "world_save status=saved")
        assert checkpoint.read_bytes().startswith(b"SMOLWS04")
        profile["furnace_checkpoint_bytes"] = checkpoint.stat().st_size
        refuse(storage_command, "checkpoint requires its configured --furnace")
        refuse([*storage_command, "--furnace", "11,64,11"], "furnace position differs")
        refuse([*storage_command, "--furnace", "10,64,8"], "furnace needs its own position")
        with running(furnace_command, root / "furnace-restored") as run:
            _, _, client, world, _ = run
            assert read(client, world, [chest_position, furnace_position, *positions]) == [5544, 6884, 0, *edited[1:]]

        v5_dir = root / "v5-checkpoints"
        v5_checkpoint = v5_dir / "world.smol"
        v5_command = [*base_command, "--world-save", str(v5_dir), "--crafting", "--inventory-policy", "items-keep"]
        with running(v5_command, root / "v5-first") as run:
            process, log, client, world, _ = run
            profile["v5_rss_kib"] = rss_kib(process)
            process.send_signal(signal.SIGUSR1)
            profile["v5_save_log"] = wait_log(process, log, "world_save status=saved")
        assert v5_checkpoint.read_bytes().startswith(b"SMOLWS05")
        profile["v5_checkpoint_bytes"] = v5_checkpoint.stat().st_size
        refuse([*base_command, "--world-save", str(v5_dir)], "checkpoint requires --crafting and an item inventory policy")
        refuse([*base_command, "--world-save", str(v5_dir), "--inventory-policy", "items-keep"], "checkpoint requires --crafting and an item inventory policy")
        with running(v5_command, root / "v5-restored") as run:
            _, _, client, world, _ = run
            assert read(client, world, [positions[0]]) == [0]

        gen_dir = root / "generated-autosave"
        gen_command = [
            str(args.binary.resolve()),
            "--bind",
            "127.0.0.1:0",
            "--generate",
            "islands",
            "--world-profile",
            "build",
            "--crafting",
            "--inventory-policy",
            "items-keep",
            "--world-save",
            str(gen_dir),
            "--autosave-secs",
            "1",
        ]
        with running(gen_command, root / "gen-first") as run:
            process, log, client, world, _ = run
            edit(client, world, [((0, 64, 0), 1)])
            profile["autosave_log"] = wait_log(process, log, "world_save status=saved")
        with running(gen_command, root / "gen-restarted") as run:
            _, _, client, world, _ = run
            assert read(client, world, [(0, 64, 0)]) == [1]

        refuse([*base_command, "--world-save", str(source / "forbidden")], "outside the source")
        assert not (source / "forbidden").exists()
        assert region.read_bytes() == original
        make_region(source, "minecraft:dirt")
        refuse(command, "template fingerprint mismatch")
        region.write_bytes(original)
        damaged = bytearray(checkpoint.read_bytes())
        damaged[-1] ^= 1
        checkpoint.write_bytes(damaged)
        refuse(command, "checksum mismatch")

    report = json.dumps({"result": "PASS", "scope": "single synthetic imported chunk, local IPC edits, release process", **profile}, indent=2)
    if args.output:
        args.output.write_text(report + "\n")
    print(report)


if __name__ == "__main__":
    main()
