#!/usr/bin/env python3
"""Derive the EntityEvent code catalog for the `edge_evt` slice.

Reads ONLY the decompiled vanilla 26.3 sources under `unz/` (read-only):
- unz/net/minecraft/world/entity/EntityEvent.java  (the code constants)
- every `broadcastEntityEvent(..., (byte) N)` /
  `new ClientboundEntityEventPacket(..., (byte) N)` literal site under unz/net
- the indirect sites (switch/ternary/parameter) listed in INDIRECT below,
  each hand-verified against the cited file:line.

The hand-written TRIGGERS table below records, per code, every emission site
found by reading the 26.3 sources (file, line, trigger summary). The script
re-scans `unz/` for literal sites and asserts the scanned set matches the
hand-verified literal expectations exactly, so any drift in `unz/` fails the
derive instead of silently changing the catalog.

Writes crates/sessions/src/vanilla_likeness/entities/edge_evt_rows.rs.
Deterministic: rows are sorted by code (0..=72).
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
UNZ = os.path.join(ROOT, "unz")
OUT = os.path.join(
    ROOT, "crates", "sessions", "src", "vanilla_likeness", "entities", "edge_evt_rows.rs"
)

# ---------------------------------------------------------------- constants

ee_java = open(os.path.join(UNZ, "net", "minecraft", "world", "entity", "EntityEvent.java")).read()
CONSTS = {}  # code -> constant name
for m in re.finditer(r"public static final byte ([A-Z0-9_]+) = (\d+);", ee_java):
    name, code = m.group(1), int(m.group(2))
    assert code not in CONSTS, f"duplicate code {code}"
    CONSTS[code] = name

assert len(CONSTS) == 64, f"EntityEvent.java must define exactly 64 constants, found {len(CONSTS)}"
assert all(1 <= c <= 72 for c in CONSTS), "constant outside 1..=72"

# Codes 0..=72 with no constant. 0 is used by Arrow (non-catalog); the rest
# are unused numbers.
GAPS = sorted(set(range(0, 73)) - set(CONSTS))
assert GAPS == [0, 29, 30, 33, 36, 37, 43, 44, 57], f"unexpected gap set: {GAPS}"

# ------------------------------------------------------- literal site scan

LITERAL_PATTERNS = [
    # broadcastEntityEvent(entity, (byte) N)
    re.compile(r"broadcastEntityEvent\(\s*[^,]+,\s*\(byte\)\s*(\d+)\s*\)"),
    # new ClientboundEntityEventPacket(entity, (byte) N)
    re.compile(r"new ClientboundEntityEventPacket\(\s*[^,]+,\s*\(byte\)\s*(\d+)\s*\)"),
]

scanned = {}  # code -> set of (relpath, line)
for dirpath, _dirnames, filenames in os.walk(os.path.join(UNZ, "net")):
    for fn in filenames:
        if not fn.endswith(".java"):
            continue
        path = os.path.join(dirpath, fn)
        rel = os.path.relpath(path, UNZ)
        try:
            text = open(path, encoding="utf-8", errors="replace").read()
        except OSError:
            continue
        for i, line in enumerate(text.splitlines(), 1):
            for pat in LITERAL_PATTERNS:
                for m in pat.finditer(line):
                    code = int(m.group(1))
                    scanned.setdefault(code, set()).add((rel, i))

# ------------------------------------------------- hand-verified trigger map
# Each entry: code -> (literal_sites, indirect_sites, summary).
# literal_sites: (relpath-under-unz, line) — must match the scan exactly.
# indirect_sites: (relpath, line, note) — parameterized/switch/ternary sites
#                 hand-verified by reading the file at that line.

T = "net/minecraft/"
TRIGGERS = {
    0: (
        [(T + "world/entity/projectile/arrow/Arrow.java", 89)],
        [],
        "NON-CATALOG: Arrow.tick — an arrow in the ground (inGroundTime >= 600) "
        "whose pickup item carries non-empty POTION_CONTENTS broadcasts event 0 "
        "and becomes pickable as an ARROW item. No EntityEvent constant exists.",
    ),
    1: (
        [(T + "world/entity/animal/rabbit/Rabbit.java", 186)],
        [(T + "world/entity/vehicle/minecart/MinecartSpawner.java", 27,
          "BaseSpawner.broadcastEvent(level, pos, 1) at BaseSpawner.java:315 "
          "(delay reset) routes id=1 to the spawner minecart as an entity event")],
        "Rabbit.jumpFromGround — every server-side rabbit jump. Also the "
        "indirect spawner-minecart delay event (see indirect site).",
    ),
    2: (
        [(T + "world/item/component/KineticWeapon.java", 111)],
        [],
        "KineticWeapon.damageEntities — broadcast on the ATTACKER after a "
        "spear stab contact dealt dismount/knockback/damage.",
    ),
    3: (
        [(T + "world/entity/LivingEntity.java", 1611),
         (T + "server/level/ServerPlayer.java", 1044),
         (T + "world/entity/projectile/throwableitemprojectile/ThrownEgg.java", 92),
         (T + "world/entity/projectile/throwableitemprojectile/Snowball.java", 70)],
        [],
        "LivingEntity.die (server side, before Pose.DYING); ServerPlayer.die; "
        "ThrownEgg.onHit and Snowball.onHit (projectile death, before discard).",
    ),
    4: (
        [(T + "world/entity/projectile/EvokerFangs.java", 106),
         (T + "world/entity/animal/golem/IronGolem.java", 183),
         (T + "world/entity/monster/Zoglin.java", 154),
         (T + "world/entity/monster/creaking/Creaking.java", 145),
         (T + "world/entity/monster/Ravager.java", 331),
         (T + "world/entity/monster/hoglin/Hoglin.java", 100),
         (T + "world/entity/monster/warden/Warden.java", 215)],
        [],
        "EvokerFangs first spike tick (sentSpikeEvent guard); "
        "IronGolem/Zoglin/Creaking/Ravager/Hoglin/Warden doHurtTarget "
        "(attack-animation event on melee hit).",
    ),
    5: (
        [],
        [],
        "DEAD CODE: defined (EntityEvent.java:14) but NO broadcast site exists "
        "anywhere in the 26.3 sources. Never observable on the wire.",
    ),
    6: (
        [(T + "world/entity/ai/goal/RunAroundLikeCrazyGoal.java", 76),
         (T + "world/entity/animal/nautilus/AbstractNautilus.java", 435),
         (T + "world/entity/animal/wolf/Wolf.java", 504),
         (T + "world/entity/animal/parrot/Parrot.java", 270),
         (T + "world/entity/animal/feline/Cat.java", 505)],
        [],
        "Taming failure: horse RunAroundLikeCrazy (makeMad), nautilus 9/10, "
        "wolf 2/3, parrot 2/3, cat 2/3.",
    ),
    7: (
        [(T + "world/entity/animal/nautilus/AbstractNautilus.java", 433),
         (T + "world/entity/animal/equine/AbstractHorse.java", 753),
         (T + "world/entity/animal/wolf/Wolf.java", 502),
         (T + "world/entity/animal/parrot/Parrot.java", 268),
         (T + "world/entity/animal/feline/Cat.java", 503)],
        [],
        "Taming success: nautilus 1/10, horse tame(), wolf 1/3, parrot 1/3, "
        "cat 1/3.",
    ),
    8: (
        [(T + "world/entity/animal/wolf/Wolf.java", 297)],
        [],
        "Wolf.aiStep — wet && !shaking && !pathFinding && onGround starts the "
        "shake animation (after leaving water/rain).",
    ),
    9: (
        [(T + "server/level/ServerPlayer.java", 1777)],
        [],
        "ServerPlayer.completeUsingItem — a non-empty using item finished "
        "(sent direct to the player's connection).",
    ),
    10: (
        [(T + "world/entity/ai/goal/EatBlockGoal.java", 44)],
        [],
        "EatBlockGoal.start — grazing mob (sheep/cow/etc.) starts eating a "
        "grass block (40-tick eat animation).",
    ),
    11: (
        [(T + "world/entity/animal/golem/IronGolem.java", 249)],
        [],
        "IronGolem.offerFlower(true) — OfferFlowerGoal.start raises the poppy "
        "(400-tick offer; 1/8000 per-tick RNG gate + gift target within 6).",
    ),
    12: (
        [(T + "world/entity/ai/behavior/VillagerMakeLove.java", 57),
         (T + "world/entity/ai/behavior/VillagerMakeLove.java", 58),
         (T + "world/entity/ai/behavior/VillagerMakeLove.java", 121)],
        [],
        "Villager breeding: love-phase hearts (1/35 per tick, both partners) "
        "and the newborn child's hearts.",
    ),
    13: (
        [(T + "world/entity/ai/behavior/VillagerMakeLove.java", 68),
         (T + "world/entity/ai/behavior/VillagerMakeLove.java", 69),
         (T + "world/entity/npc/villager/Villager.java", 616)],
        [],
        "Villager angry: no vacant bed at birth (both partners) and "
        "setLastHurtByMob by a living player (Villager.java:616).",
    ),
    14: (
        [(T + "world/entity/npc/villager/Villager.java", 223),
         (T + "world/entity/ai/behavior/AssignProfessionFromJobSite.java", 27)],
        [(T + "world/entity/ai/behavior/AcquirePoi.java", 95,
          "onPoiAcquisitionEvent parameter; VillagerGoalPackages.java:40,42 "
          "pass Optional.of((byte) 14) for HOME (bed) and MEETING_POINT")],
        "Villager happy: customServerAiStep after a trade with a player "
        "(lastTradedPlayer), job-site profession assignment, and POI "
        "acquisition (bed claim / meeting point).",
    ),
    15: (
        [(T + "world/entity/monster/Witch.java", 166)],
        [],
        "Witch.aiStep — random.nextFloat() < 7.5E-4 per tick (hat-magic "
        "animation). Pure per-tick RNG, no bounded invariant.",
    ),
    16: (
        [(T + "world/entity/monster/zombie/ZombieVillager.java", 206)],
        [],
        "ZombieVillager.startConverting — cure start (golden apple + weakness "
        "in mobInteract, 3600..6000 ticks) or load; sets DATA_CONVERTING_ID.",
    ),
    17: (
        [(T + "world/entity/projectile/FireworkRocketEntity.java", 191)],
        [],
        "FireworkRocketEntity.explode — life > lifetime (lifetime = "
        "10*(1+flightDuration) + nextInt(6) + nextInt(7), or NBT LifeTime); "
        "broadcast + EXPLODE game event + damage + discard.",
    ),
    18: (
        [(T + "world/entity/ai/behavior/VillagerMakeLove.java", 40),
         (T + "world/entity/ai/behavior/VillagerMakeLove.java", 41),
         (T + "world/entity/animal/Animal.java", 188),
         (T + "world/entity/animal/Animal.java", 237),
         (T + "world/entity/animal/fox/Fox.java", 940),
         (T + "world/entity/animal/allay/Allay.java", 282)],
        [],
        "Love hearts: villager breeding start (both), Animal.setInLove, "
        "Animal.finalizeSpawnChildFromBreeding, fox breeding, allay "
        "duplication (dancing + amethyst shard).",
    ),
    19: (
        [(T + "world/entity/animal/squid/Squid.java", 131)],
        [],
        "Squid.aiStep — server-side tentacle loop completion "
        "(tentacleMovement > 2*pi); tentacleSpeed in (0.1, 0.2] gives a "
        "32..63-tick period.",
    ),
    20: (
        [(T + "world/entity/Mob.java", 373)],
        [],
        "Mob.spawnAnim server side — poof/spawn animation request. Callers: "
        "BaseSpawner.java:229 (spawner spawn), Silverfish.java:233 (merge), "
        "InfestedBlock.java:47 (infested break).",
    ),
    21: (
        [(T + "world/entity/monster/Guardian.java", 453)],
        [],
        "Guardian laser-charge start (before the beam damage window).",
    ),
    # 22/23, 24..28: indirect only (ternary / switch) — see INDIRECT below.
    31: (
        [(T + "world/entity/projectile/FishingHook.java", 466)],
        [],
        "FishingHook.retrieve — the bobber is reeled in.",
    ),
    32: (
        [(T + "world/entity/decoration/ArmorStand.java", 350)],
        [],
        "ArmorStand.hurtServer — non-creative-player hit with a "
        "CAN_BREAK_ARMOR_STAND damage type when gameTime - lastHit > 5 "
        "wobbles; within 5 ticks the stand breaks instead.",
    ),
    34: (
        [(T + "world/entity/animal/golem/IronGolem.java", 252)],
        [],
        "IronGolem.offerFlower(false) — the 400-tick flower offer ends "
        "(OfferFlowerGoal.stop or expiry).",
    ),
    35: (
        [(T + "world/entity/LivingEntity.java", 1542)],
        [],
        "Totem of the Undying death protection: setHealth(1) + effects, then "
        "broadcast (LivingEntity.checkTotemProtection path).",
    ),
    38: (
        [(T + "world/entity/animal/dolphin/Dolphin.java", 409),
         (T + "world/entity/animal/dolphin/Dolphin.java", 455)],
        [],
        "Dolphin treasure hunt: start() found a DOLPHIN_LOCATED structure "
        "within 50 blocks; tick() re-broadcasts while travelling "
        "(1/adjustedTickDelay(80) per tick). Requires a shipwreck/ruin in "
        "the world — not present on a flat harness world.",
    ),
    39: (
        [(T + "world/entity/monster/Ravager.java", 228)],
        [],
        "Ravager.blockedByItem — a shield-blocked ravager melee attack with "
        "roarTick == 0 and random < 0.5 stuns it 40 ticks.",
    ),
    40: (
        [(T + "world/entity/animal/feline/Ocelot.java", 183)],
        [],
        "Ocelot.mobInteract with OCELOT_FOOD (cod/salmon), not yet trusting: "
        "2/3 chance — trust fails.",
    ),
    41: (
        [(T + "world/entity/animal/feline/Ocelot.java", 180)],
        [],
        "Ocelot.mobInteract with OCELOT_FOOD, not yet trusting: 1/3 chance — "
        "the ocelot trusts (setTrusting(true)).",
    ),
    42: (
        [(T + "world/entity/npc/villager/Villager.java", 231)],
        [],
        "Villager.customServerAiStep — 1% per tick while an active raid is "
        "at the villager's position (sweat animation). RNG + raid-gated.",
    ),
    45: (
        [(T + "world/entity/animal/fox/Fox.java", 235)],
        [],
        "Fox tick — holding an edible item, ticksSinceEaten in (560, 600]: "
        "10% per tick eats (sound + event). RNG-gated window.",
    ),
    46: (
        [(T + "world/entity/LivingEntity.java", 3965)],
        [],
        "LivingEntity.checkPositionAndTeleport with showParticles=true — "
        "successful randomTeleport. Caller with true: Enderman.java:282 "
        "(enderman teleport); Cat.java:647 passes false.",
    ),
    # 47..52, 65, 68: indirect via entityEventForEquipmentBreak — see below.
    53: (
        [(T + "world/level/block/HoneyBlock.java", 125)],
        [],
        "HoneyBlock.maybeDoSlideEffects — an entity sliding on honey: a "
        "second, independent random.nextInt(5) == 0 roll broadcasts 53 "
        "(the sound roll before it is a separate nextInt(5)).",
    ),
    54: (
        [(T + "world/level/block/HoneyBlock.java", 49)],
        [],
        "HoneyBlock.fallOn — an entity with fallDistance > 0 lands on honey "
        "(Entity.checkFallDamage -> Block.fallOn, Entity.java:1680).",
    ),
    55: (
        [(T + "world/entity/LivingEntity.java", 3171)],
        [],
        "LivingEntity.handleHandSwap — the equipment delta is exactly a "
        "mainhand/offhand swap (sent to tracking players, direct items "
        "removed from the delta).",
    ),
    56: (
        [(T + "world/entity/animal/wolf/Wolf.java", 320)],
        [],
        "Wolf.tick — a shaking wolf is again in water/rain: cancelShake().",
    ),
    58: (
        [(T + "world/entity/ai/behavior/PrepareRamNearestTarget.java", 97)],
        [],
        "Goat ram behavior — the goat reached its ram start position.",
    ),
    59: (
        [(T + "world/entity/ai/behavior/PrepareRamNearestTarget.java", 73),
         (T + "world/entity/ai/behavior/PrepareRamNearestTarget.java", 90),
         (T + "world/entity/ai/behavior/RamTarget.java", 123)],
        [],
        "Goat ram end: stop without RAM_TARGET memory, target moved, and "
        "RamTarget completion.",
    ),
    60: (
        [(T + "world/entity/LivingEntity.java", 582),
         (T + "world/level/block/entity/CreakingHeartBlockEntity.java", 234)],
        [],
        "LivingEntity.tickDeath — deathTime >= 20, then remove(KILLED); and "
        "creaking spawn from its heart.",
    ),
    61: (
        [(T + "world/entity/monster/warden/Warden.java", 645)],
        [],
        "Warden onReceiveVibration — a vibration is received (tendril "
        "shiver + click sound). Sound/vibration-driven.",
    ),
    62: (
        [(T + "world/entity/ai/behavior/warden/SonicBoom.java", 46)],
        [],
        "Warden SonicBoom behavior start (charge sound + attack cooldown).",
    ),
    63: (
        [(T + "world/entity/animal/sniffer/Sniffer.java", 249)],
        [],
        "Sniffer.onDiggingStart — sets DATA_DROP_SEED_AT_TICK = tickCount + "
        "120 and broadcasts the digging-sound event.",
    ),
    64: (
        [(T + "world/entity/animal/armadillo/ArmadilloAi.java", 149)],
        [],
        "Armadillo peek while SCARED, on ground, danger around, "
        "nextPeekTimer == 0.",
    ),
    66: (
        [(T + "world/entity/monster/creaking/Creaking.java", 163)],
        [],
        "Creaking.hurtServer — hurt by a valid source while not animating: "
        "invulnerabilityAnimationRemainingTicks = 8 + shake event.",
    ),
    67: (
        [(T + "world/entity/LivingEntity.java", 445)],
        [],
        "LivingEntity underwater tick — air supply hits 0 and drowning "
        "damage applies (2.0F), with the drown-particle event.",
    ),
    69: (
        [(T + "world/entity/monster/Ravager.java", 262)],
        [],
        "Ravager.roar — called when roarTick counts down to 10 "
        "(Ravager.java:180-181): damages + knocks back entities within 4 "
        "blocks, then broadcasts.",
    ),
    70: (
        [(T + "world/entity/vehicle/minecart/MinecartTNT.java", 172)],
        [],
        "MinecartTNT.primeFuse — fuse = 80, gated by the tnt_explodes "
        "gamerule. Triggers: activateMinecart(state=true) from a powered "
        "activator rail (NewMinecartBehavior.java:269 / "
        "OldMinecartBehavior.java:67) or the client event echo "
        "(handleEntityEvent 70).",
    ),
    71: (
        [(T + "world/entity/vehicle/boat/AbstractBoat.java", 328)],
        [],
        "AbstractBoat.tickBubbleColumn — a boat in a DOWNWARD bubble column "
        "whose 60-tick bubbleTime countdown reaches 0: ejects passengers, "
        "broadcasts, applies the column effect.",
    ),
    72: (
        [(T + "world/entity/vehicle/boat/AbstractBoat.java", 330)],
        [],
        "AbstractBoat.tickBubbleColumn — an UPWARD bubble column countdown "
        "reaching 0: broadcasts + applies the column effect.",
    ),
}

# Codes 22/23, 24..28 and 47..52/65/68 are emitted through switches/ternaries
# (no `(byte) N` literal at the broadcast). Hand-verified indirect sites:
INDIRECT = {
    22: (T + "server/MinecraftServer.java", 2385,
         "onGameRuleChanged: `int event = value ? 22 : 23` for "
         "GameRules.REDUCED_DEBUG_INFO; sent to every player's connection."),
    23: (T + "server/MinecraftServer.java", 2385,
         "onGameRuleChanged: reduced_debug_info false -> 23 (same site as 22)."),
    24: (T + "server/players/PlayerList.java", 642,
         "sendPlayerPermissionLevel switch: ALL -> 24 (join/op/deop)."),
    25: (T + "server/players/PlayerList.java", 642,
         "sendPlayerPermissionLevel switch: MODERATORS -> 25."),
    26: (T + "server/players/PlayerList.java", 642,
         "sendPlayerPermissionLevel switch: GAMEMASTERS -> 26."),
    27: (T + "server/players/PlayerList.java", 642,
         "sendPlayerPermissionLevel switch: ADMINS -> 27."),
    28: (T + "server/players/PlayerList.java", 642,
         "sendPlayerPermissionLevel switch: OWNERS -> 28."),
    47: (T + "world/entity/LivingEntity.java", 4203,
         "onEquippedItemBroken -> entityEventForEquipmentBreak: MAINHAND 47 "
         "(switch case at LivingEntity.java:4170-4172)."),
    48: (T + "world/entity/LivingEntity.java", 4203,
         "entityEventForEquipmentBreak: OFFHAND 48."),
    49: (T + "world/entity/LivingEntity.java", 4203,
         "entityEventForEquipmentBreak: HEAD 49."),
    50: (T + "world/entity/LivingEntity.java", 4203,
         "entityEventForEquipmentBreak: CHEST 50."),
    51: (T + "world/entity/LivingEntity.java", 4203,
         "entityEventForEquipmentBreak: LEGS 51 (switch lists FEET before LEGS)."),
    52: (T + "world/entity/LivingEntity.java", 4203,
         "entityEventForEquipmentBreak: FEET 52."),
    65: (T + "world/entity/LivingEntity.java", 4203,
         "entityEventForEquipmentBreak: BODY 65 (wolf armor, Wolf.java:406)."),
    68: (T + "world/entity/LivingEntity.java", 4203,
         "entityEventForEquipmentBreak: SADDLE 68."),
}

# ------------------------------------------------------- cross-check the scan

# Every code 0..=72 must be accounted for: TRIGGERS (literal and/or indirect),
# INDIRECT, or the unused-number set.
unused = sorted(set(range(1, 73)) - set(TRIGGERS) - set(INDIRECT))
assert unused == [29, 30, 33, 36, 37, 43, 44, 57], f"unexpected unused codes: {unused}"

errors = []
for code in range(0, 73):
    lit_expect = set()
    if code in TRIGGERS:
        lit_expect = {(p, ln) for (p, ln) in TRIGGERS[code][0]}
    got = scanned.get(code, set())
    if lit_expect != got:
        missing = lit_expect - got
        extra = got - lit_expect
        errors.append(f"code {code}: hand-expected literal sites {sorted(lit_expect)} "
                      f"!= scanned {sorted(got)} (missing {sorted(missing)}, extra {sorted(extra)})")

if errors:
    print("DERIVE FAILURE — literal-site drift between the hand-verified table and unz/:",
          file=sys.stderr)
    for e in errors:
        print("  " + e, file=sys.stderr)
    sys.exit(1)

# Verify the indirect sites still contain the expected shape.
def check_contains(rel, line, needle):
    path = os.path.join(UNZ, rel)
    lines = open(path, encoding="utf-8", errors="replace").read().splitlines()
    assert line <= len(lines), f"{rel}:{line} out of range"
    window = "\n".join(lines[max(0, line - 9):line + 2])
    assert needle in window, f"{rel}:{line}: expected {needle!r} near site"

check_contains(T + "server/MinecraftServer.java", 2385, "22 : 23")
check_contains(T + "server/players/PlayerList.java", 642, "ClientboundEntityEventPacket")
check_contains(T + "world/entity/LivingEntity.java", 4203, "entityEventForEquipmentBreak")
check_contains(T + "world/entity/vehicle/minecart/MinecartSpawner.java", 27, "broadcastEntityEvent")
check_contains(T + "world/level/BaseSpawner.java", 315, "broadcastEvent(level, pos, 1)")
check_contains(T + "world/entity/ai/behavior/AcquirePoi.java", 95, "broadcastEntityEvent")
check_contains(T + "world/entity/ai/behavior/VillagerGoalPackages.java", 40, "Optional.of((byte) 14)")
check_contains(T + "server/level/ServerPlayer.java", 1777, "(byte) 9")

# equipment-break switch mapping (hand-read; re-verify the pairs)
le = open(os.path.join(UNZ, T + "world/entity/LivingEntity.java")).read()
m = re.search(r"entityEventForEquipmentBreak.*?switch", le, re.S)
assert m, "entityEventForEquipmentBreak switch not found"
seg = le[m.end():m.end() + 1200]
pairs = dict(re.findall(r"case (\w+):\s*\n\s*b0 = (\d+);", seg))
assert pairs == {"MAINHAND": "47", "OFFHAND": "48", "HEAD": "49", "CHEST": "50",
                 "FEET": "52", "LEGS": "51", "BODY": "65", "SADDLE": "68"}, \
    f"equipment-break switch drift: {pairs}"

# ------------------------------------------------------------ rust emission

# Coverage status per code (hand-assigned; see entities-edge_evt.md).
COVERAGE = {
    0: "not_covered:non-catalog spectral-arrow pickup event; needs a source trace of which arrows carry POTION_CONTENTS (open question OQ-2)",
    1: "stock_first:edge_evt_stock.rs (rabbit hop, bounded window)",
    2: "covered:combat/pvp_kinetic.rs (spear stab); negative row edge_evt_smolmc.rs (non-spear attack emits none)",
    3: "covered:entities/lifecycle.rs + combat/death.rs + edge_sync_events.rs (mob/player death); NEW snowball.onHit row in edge_evt_smolmc.rs",
    4: "covered:combat/edge_mobcfg_hostiles.rs (evoker fangs); NEW negative row edge_evt_smolmc.rs (zombie melee emits none)",
    5: "unused:dead code — no 26.3 broadcast site; negative rows assert it never fires",
    6: "covered:entities/edge_sync_events.rs (wolf taming smoke) + sibling edge_breed (not primary here)",
    7: "covered:entities/edge_sync_events.rs (wolf taming hearts) + sibling edge_breed (not primary here)",
    8: "stock_first:edge_evt_stock.rs (wolf rain shake, bounded)",
    9: "covered:survival/eating.rs (player complete using item)",
    10: "covered:entities/ai_deep.rs (sheep graze)",
    11: "not_covered:iron golem flower offer — 1/8000 per-tick RNG gate, no bounded invariant",
    12: "covered:entities/ai_deep.rs + mobs_deep.rs (animals) — villager variant owned by sibling edge_breed",
    13: "stock_first:edge_evt_stock.rs (player hurts villager -> angry)",
    14: "covered:world/edge_wres_misc_raids.rs (bed-claim POI acquisition precondition)",
    15: "not_covered:witch hat magic — 7.5E-4 per-tick RNG, no bounded invariant",
    16: "stock_first:edge_evt_stock.rs (zombie villager cure start)",
    17: "stock_first:edge_evt_stock.rs (firework rocket explosion, NBT LifeTime)",
    18: "covered:entities/ai_deep.rs + mobs_deep.rs + animal_food_matrix.rs — sibling edge_breed owns adjacency",
    19: "stock_first:edge_evt_stock.rs (squid tentacle sync, bounded period invariant)",
    20: "covered:entities/edge_spawn_spawner.rs (spawner spawnAnim)",
    21: "covered:combat/edge_mobcfg_hostiles.rs (guardian laser charge)",
    22: "covered:world/edge_waudit_net_rules.rs (reduced_debug_info toggle)",
    23: "covered:world/edge_waudit_net_rules.rs (reduced_debug_info toggle)",
    24: "covered:world/commands_matrix.rs + protocol/join.rs (permission level on join)",
    25: "not_covered:MODERATORS permission level — needs a LevelBasedPermissionSet fixture beyond the harness",
    26: "not_covered:GAMEMASTERS permission level — same mask as 25",
    27: "not_covered:ADMINS permission level — same mask as 25",
    28: "covered:world/edge_cmds_tp.rs + commands_matrix.rs (op -> OWNERS)",
    31: "covered:entities/projectiles_deep.rs (bobber reel-in)",
    32: "stock_first:edge_evt_stock.rs (armor stand wobble + 5-tick break threshold)",
    34: "not_covered:paired with 11 (same 1/8000 RNG gate)",
    35: "covered:combat/edge_defense_totem.rs (totem of the undying)",
    38: "not_covered:dolphin treasure hunt — requires a DOLPHIN_LOCATED structure within 50 blocks (absent on flat harness worlds)",
    39: "not_covered:ravager stun — 50% RNG per blocked hit + AI timing; no command trigger",
    40: "stock_first:edge_evt_stock.rs (ocelot trust failure)",
    41: "stock_first:edge_evt_stock.rs (ocelot trust success)",
    42: "not_covered:villager sweat — 1% per-tick RNG gated on an active raid at the villager position",
    45: "not_covered:fox eat — RNG-gated (560,600] window + fox equipment setup",
    46: "not_covered:enderman random teleport — AI/RNG-driven, no command trigger (cat path passes showParticles=false)",
    47: "covered:items/durability_components.rs (tool break, MAINHAND)",
    48: "not_covered:OFFHAND break — needs a breakable off-hand item (shield durability is combat/items territory)",
    49: "covered:items/durability_components.rs (armor break, HEAD)",
    50: "stock_first:edge_evt_stock.rs (armor break, CHEST slot)",
    51: "stock_first:edge_evt_stock.rs (armor break, LEGS slot)",
    52: "stock_first:edge_evt_stock.rs (armor break, FEET slot)",
    53: "not_covered:honey slide — 1/5 per-tick RNG during sliding; slide physics not command-triggerable",
    54: "stock_first:edge_evt_stock.rs (fall onto honey block)",
    55: "covered:items/hands.rs (hand swap)",
    56: "stock_first:edge_evt_stock.rs (wolf shake cancel under rain, paired with 8)",
    58: "not_covered:goat ram start — brain-behavior AI driven, no deterministic trigger",
    59: "not_covered:goat ram end — same mask as 58",
    60: "covered:entities/lifecycle.rs + combat/death.rs + combat/mobs.rs (death poof)",
    61: "not_covered:warden tendril shiver — vibration/sound-driven anger system (scout exclusion 6)",
    62: "not_covered:warden sonic charge — same anger-system mask as 61",
    63: "not_covered:sniffer digging — AI sniffing/digging behavior, no command trigger",
    64: "not_covered:armadillo peek — AI danger-state behavior, no command trigger",
    65: "not_covered:BODY slot break — only caller is wolf armor (Wolf.java:406); wolf not in the harness setup budget",
    66: "not_covered:creaking invulnerability shake — creaking not summonable in the harness setup budget",
    67: "covered:survival/air.rs + entities/edge_phys_hazards.rs (drowning particles)",
    68: "not_covered:SADDLE slot break — no hurtAndBreak caller passes SADDLE in 26.3 (grep-verified); emission path dead like code 5",
    69: "not_covered:ravager roar — follows the stun RNG path; no command trigger",
    70: "stock_first:edge_evt_stock.rs (TNT minecart prime on powered activator rail)",
    71: "not_covered:boat sink — needs a sustained downward bubble column (60+ ticks); heavy world setup, deferred",
    72: "not_covered:boat launch — same bubble-column mask as 71",
}
assert set(COVERAGE) == set(range(0, 73)) - {29, 30, 33, 36, 37, 43, 44, 57}, \
    "COVERAGE must describe every catalogued code"

def rust_str(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'

rows = []
for code in range(0, 73):
    if code in (29, 30, 33, 36, 37, 43, 44, 57):
        const = "None"
        name = "UNUSED"
        summary = ("Unused code number: no EntityEvent constant and no broadcast "
                   "site in 26.3.")
        triggers_rs = ""
        coverage = "unused"
    else:
        const_name = CONSTS.get(code)
        const = f"Some({rust_str(const_name)})" if const_name else "None"
        name = const_name or "NON_CATALOG"
        lit, indir, summary = TRIGGERS.get(code, ([], [], ""))
        parts = []
        for (p, ln) in lit:
            parts.append(f'        EvtTrigger {{ site: {rust_str(p)}, line: {ln}, literal: true, summary: {rust_str(summary)} }},')
        for (p, ln, note) in indir:
            parts.append(f'        EvtTrigger {{ site: {rust_str(p)}, line: {ln}, literal: false, summary: {rust_str(note)} }},')
        if code in INDIRECT:
            p, ln, note = INDIRECT[code]
            parts.append(f'        EvtTrigger {{ site: {rust_str(p)}, line: {ln}, literal: false, summary: {rust_str(note)} }},')
        if not parts:
            # dead code (5): record the constant declaration itself.
            # EntityEvent.java lists the consecutive constants 1..28 on
            # lines 10..37, so constant N sits on line 9 + N (STOP_ATTACKING
            # = 5 is on line 14).
            decl_line = 9 + code if 1 <= code <= 28 else 0
            parts.append(f'        EvtTrigger {{ site: {rust_str(T + "world/entity/EntityEvent.java")}, line: {decl_line}, literal: false, summary: {rust_str("declaration only — no emission site in 26.3")} }},')
        triggers_rs = "\n".join(parts)
        coverage = COVERAGE[code]
    rows.append(
        "    EvtSpec {\n"
        f"        code: {code},\n"
        f"        constant: {const},\n"
        f"        java_name: {rust_str(name)},\n"
        f"        triggers: &[\n{triggers_rs}\n        ],\n"
        f"        coverage: {rust_str(coverage)},\n"
        "    },"
    )

header = f"""// @generated by scripts/vanilla_likeness/edge_evt_derive.py from unz/ (MC 26.3).
// Source: world/entity/EntityEvent.java (the 64 code constants) + every
// broadcastEntityEvent / ClientboundEntityEventPacket literal site under
// unz/net (re-scanned and cross-checked at derive time) + the hand-verified
// indirect sites (switches/ternaries/parameters). Do not hand-edit; rerun the
// derive script instead.
//
// One row per code number 0..=72: 64 constants, 8 unused numbers
// (29, 30, 33, 36, 37, 43, 44, 57) and the non-catalog code 0 (Arrow pickup).
// `triggers[].literal` marks sites that appear as `(byte) N` at the emission
// call; `literal: false` marks indirect sites (parameter/switch/ternary)
// whose exact line was hand-verified when the table was written.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvtTrigger {{
    /// Path relative to `unz/`.
    pub site: &'static str,
    /// Line of the emission call (or of the indirect handoff).
    pub line: u32,
    /// True when the site passes the code as a `(byte) N` literal.
    pub literal: bool,
    /// Hand-verified trigger summary.
    pub summary: &'static str,
}}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvtSpec {{
    /// The wire code (ClientboundEntityEventPacket `eventId`, a byte).
    pub code: i8,
    /// The EntityEvent.java constant name, if one exists.
    pub constant: Option<&'static str>,
    /// Constant name or NON_CATALOG/UNUSED placeholder.
    pub java_name: &'static str,
    /// Every emission site found in the 26.3 sources.
    pub triggers: &'static [EvtTrigger],
    /// Coverage status (see docs/vanilla-likeness/areas/entities-edge_evt.md).
    pub coverage: &'static str,
}}

impl EvtSpec {{
    /// True for the eight code numbers with no constant and no site.
    pub fn unused(&self) -> bool {{
        self.constant.is_none() && self.triggers.iter().all(|t| t.literal == false && t.summary.contains("Unused"))
    }}
}}

pub const ENTITY_EVENT_CATALOG: &[EvtSpec] = &[
"""

footer = "];\n"

with open(OUT, "w") as f:
    f.write(header + "\n".join(rows) + "\n" + footer)

# Keep the generated file rustfmt-stable so regeneration is a no-op diff
# (the sibling edge_sync2_rows.rs convention). If rustfmt is unavailable the
# raw output still compiles; formatting is cosmetic.
import shutil
import subprocess

rustfmt = shutil.which("rustfmt")
if rustfmt:
    subprocess.run([rustfmt, "--edition", "2024", OUT], check=False)
else:
    print("warning: rustfmt not found; generated file left unformatted")

print(f"wrote {OUT}")
print(f"constants: {len(CONSTS)}  rows: 73  unused numbers: {unused}")
print(f"literal sites scanned: {sum(len(v) for v in scanned.values())}")
