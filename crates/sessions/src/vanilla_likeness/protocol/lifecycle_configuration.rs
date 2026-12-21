//! 26.3 CONFIGURATION-state lifecycle on a raw connection (Track C pattern
//! `state_transitions::connect_raw_to_configuration`). Every expectation is
//! sourced from `unz/` (MC 26.3) only:
//! - `server/network/ServerConfigurationPacketListenerImpl.java`
//!   (`startConfiguration:84-102`, `handleSelectKnownPacks:150-158`,
//!   `handleConfigurationFinished:166-192`, `finishCurrentTask:236-247`);
//! - `server/network/config/SynchronizeRegistriesTask.java` (`start:32-34`,
//!   `sendRegistries:36-43`, `handleResponse:45-52`);
//! - `core/RegistrySynchronization.java` (`packRegistries:28-32`,
//!   `packRegistry:34-60`, `PackedRegistryEntry:84-87`);
//! - `tags/TagNetworkSerialization.java` (`serializeTagsToNetwork:29-35`,
//!   `serializeToNetwork:37-55`, `NetworkPayload:75-83`);
//! - `network/protocol/configuration/*` + `network/protocol/common/*` codecs;
//! - `network/Connection.java` (`exceptionCaught:110-153`);
//! - `server/MinecraftServer.java` (`getServerModName:1332-1334`),
//!   `server/dedicated/DedicatedServer.java` (`createServerLinks:908-914`),
//!   `world/flag/FeatureFlags.java` (38-49),
//!   `world/level/WorldDataConfiguration.java` (11-17);
//! - `resources/RegistryDataLoader.java` (`SYNCHRONIZED_REGISTRIES:101`),
//!   `core/registries/Registries.java` (key identifiers, 246-297),
//!   `server/packs/repository/BuiltInPackSource.java:28`,
//!   `server/packs/repository/KnownPack.java:13-15`;
//! - `unz/data/minecraft/tags/**` (same-build tag inventory).
//!
//! Stock witnesses: not applicable — no stock configuration-capture path is
//! established for this slice (parent brief), so every case is SmolMC-only.
//! Reds are defect reports; expectations are never relaxed to match SmolMC.

use crate::vanilla_likeness::harness::codec::{Nbt, Rd, Wr};
use crate::vanilla_likeness::harness::{Server, Spec, real_deadline};
use crate::vanilla_likeness::vanilla;
use smolmc_network::transport::{ByteBudget, Connection, Packet};
use std::time::Duration;
use tokio::net::TcpStream;

/// Mirror of the harness `serve_post_login` fixed key (`harness/mod.rs:174`);
/// Track C connections enable it directly, as `state_transitions.rs:9` does.
const SHARED_KEY: [u8; 16] = [7; 16];
const READ_LIMIT: Duration = Duration::from_secs(5);

/// `RegistryDataLoader.SYNCHRONIZED_REGISTRIES` (`RegistryDataLoader.java:101`),
/// in source order. Key identifiers from `Registries.java:246-297`
/// (`createRegistryKey` → `Identifier.withDefaultNamespace`, e.g.
/// `BIOME = "worldgen/biome"` at :247, `BLOCK_STATE_PROVIDER =
/// "worldgen/block_state_provider"` at :248). `packRegistries`
/// (`RegistrySynchronization.java:28-32`) iterates this exact list in order,
/// emitting one `ClientboundRegistryDataPacket` per looked-up registry.
const SYNCHRONIZED_REGISTRIES: [&str; 32] = [
    "minecraft:worldgen/biome",
    "minecraft:chat_type",
    "minecraft:trim_pattern",
    "minecraft:trim_material",
    "minecraft:wolf_variant",
    "minecraft:wolf_sound_variant",
    "minecraft:pig_variant",
    "minecraft:pig_sound_variant",
    "minecraft:frog_variant",
    "minecraft:cat_variant",
    "minecraft:cat_sound_variant",
    "minecraft:cow_sound_variant",
    "minecraft:cow_variant",
    "minecraft:chicken_sound_variant",
    "minecraft:chicken_variant",
    "minecraft:zombie_nautilus_variant",
    "minecraft:painting_variant",
    "minecraft:sulfur_cube_archetype",
    "minecraft:dimension_type",
    "minecraft:damage_type",
    "minecraft:banner_pattern",
    "minecraft:enchantment",
    "minecraft:jukebox_song",
    "minecraft:instrument",
    "minecraft:test_environment",
    "minecraft:test_instance",
    "minecraft:dialog",
    "minecraft:world_clock",
    "minecraft:timeline",
    "minecraft:decorated_pot_pattern",
    "minecraft:block_transformer",
    "minecraft:worldgen/block_state_provider",
];

/// The `UPDATE_TAGS` key set, derived from `unz/` only.
/// `networkSafeRegistries` (`RegistrySynchronization.java:73-78`) =
/// networked registries (WORLD-and-above layers ∩ `SYNCHRONIZED_REGISTRIES`,
/// `:63-70` + `:24`) plus the STATIC layer, which is built from
/// `BuiltInRegistries` (`RegistryLayer.java:13,17-18`). Empty tag payloads
/// are filtered (`TagNetworkSerialization.java:32-34`), so a registry is
/// present iff it is (BuiltIn ∪ SYNCHRONIZED) AND owns ≥1 tag file in
/// `unz/data/minecraft/tags/`. Verified members:
/// - STATIC/BuiltIn holders with tag files (7): `block`, `item`, `fluid`,
///   `entity_type`, `game_event`, `potion`, `point_of_interest_type`
///   (`BuiltInRegistries.java` registers all seven; none is SYNCHRONIZED).
/// - SYNCHRONIZED holders with tag files (8): `banner_pattern`,
///   `damage_type`, `dialog`, `enchantment`, `instrument`,
///   `painting_variant`, `timeline`, `worldgen/biome`
///   (`RegistryDataLoader.java:101`; `tags/worldgen/biome` = 35 files +
///   `has_structure/` 52 files).
/// Excluded datapack-only registries (NOT BuiltIn, NOT SYNCHRONIZED ⇒ not
/// network-safe): `villager_trade` (`RegistryDataLoader.java:98`
/// WORLD_REGISTRIES only; absent from `BuiltInRegistries.java`),
/// `worldgen/feature`, `worldgen/structure`, `worldgen/world_preset`,
/// `worldgen/flat_level_generator_preset` — tag files for them cannot reach
/// this packet. Cross-check: the same-build generator's network-safe filter
/// (`scripts/inventory_registry_names.py:43-45`: SYNCHRONIZED names ∪ the
/// same 7 built-ins) yields this exact set.
const NETWORK_SAFE_TAG_REGISTRIES: [&str; 15] = [
    "minecraft:banner_pattern",
    "minecraft:block",
    "minecraft:damage_type",
    "minecraft:dialog",
    "minecraft:enchantment",
    "minecraft:entity_type",
    "minecraft:fluid",
    "minecraft:game_event",
    "minecraft:instrument",
    "minecraft:item",
    "minecraft:painting_variant",
    "minecraft:point_of_interest_type",
    "minecraft:potion",
    "minecraft:timeline",
    "minecraft:worldgen/biome",
];

/// Raw TCP connection driven through login/compression into Configuration,
/// replicating `state_transitions::connect_raw_to_configuration` (lines
/// 33-80) locally so this file adds no shared-harness surface.
async fn connect_raw_to_configuration(server: &Server, name: &str) -> Connection {
    let mut conn = Connection::new(
        TcpStream::connect(server.address).await.unwrap(),
        ByteBudget::new(4 << 20),
    );
    conn.inbound.receive_server_packets().unwrap();
    conn.inbound.set_work_limit(8 << 20).unwrap();
    conn.enable_encryption(&SHARED_KEY).unwrap();

    let mut hello = Wr::packet(vanilla::login_sb::HELLO);
    hello.string(name).raw(&[0; 16]);
    conn.outbound.send(&hello.0).await.unwrap();

    let p = real_deadline(READ_LIMIT, "login compression", conn.inbound.read_packet())
        .await
        .expect("login compression");
    let mut r = Rd::new(&p);
    assert_eq!(r.varint().unwrap(), vanilla::login_cb::LOGIN_COMPRESSION);
    let threshold = r.varint().unwrap();
    conn.enable_compression(threshold as usize).unwrap();

    let p = real_deadline(READ_LIMIT, "login finished", conn.inbound.read_packet())
        .await
        .expect("login finished");
    let mut r = Rd::new(&p);
    assert_eq!(r.varint().unwrap(), vanilla::login_cb::LOGIN_FINISHED);

    conn.outbound
        .send(&Wr::packet(vanilla::login_sb::LOGIN_ACKNOWLEDGED).0)
        .await
        .unwrap();
    conn.outbound
        .send(&client_info_packet(
            vanilla::configuration_sb::CLIENT_INFORMATION,
            8,
        ))
        .await
        .unwrap();
    conn
}

fn client_info_packet(packet_id: i32, view_distance: u8) -> Vec<u8> {
    let mut w = Wr::packet(packet_id);
    w.string("en_us")
        .u8(view_distance)
        .varint(0) // ChatVisiblity.FULL
        .bool(true)
        .u8(0x7f)
        .varint(1) // HumanoidArm.RIGHT
        .bool(false)
        .bool(true)
        .varint(0); // ParticleStatus.ALL
    w.finish()
}

async fn read_config(conn: &mut Connection, what: &'static str) -> Packet {
    real_deadline(READ_LIMIT, what, conn.inbound.read_packet())
        .await
        .unwrap_or_else(|e| panic!("vanilla expects {what}; connection closed without it: {e}"))
}

/// `ServerboundSelectKnownPacks` reply (`KnownPack.STREAM_CODEC` list:
/// `KnownPack.java:11` = namespace, id, version strings).
fn known_packs_reply(packs: &[(&str, &str, &str)]) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::configuration_sb::SELECT_KNOWN_PACKS);
    w.varint(packs.len() as i32);
    for (ns, id, version) in packs {
        w.string(ns).string(id).string(version);
    }
    w.finish()
}

/// `ClientboundRegistryDataPacket` (`ClientboundRegistryDataPacket.java:15-18`):
/// registry-key Identifier (STRING_UTF8, `Identifier.java:21`) then
/// `PackedRegistryEntry` list: entry Identifier + `ByteBufCodecs.TAG`
/// optional (`RegistrySynchronization.java:86`).
fn decode_registry_data(r: &mut Rd) -> (String, Vec<(String, Option<Nbt>)>) {
    let registry = r.identifier().expect("registry key");
    let n = r.varint().expect("entry count");
    let mut entries = Vec::new();
    for _ in 0..n.max(0) {
        let name = r.identifier().expect("entry id");
        let data = if r.bool().expect("contents flag") {
            Some(r.nbt().expect("entry NBT"))
        } else {
            None
        };
        entries.push((name, data));
    }
    (registry, entries)
}

/// `ClientboundUpdateTagsPacket` (`ClientboundUpdateTagsPacket.java:14-16`) =
/// map over `ResourceKey.REGISTRY_STREAM_CODEC` (Identifier string) of
/// `NetworkPayload.STREAM_CODEC` (`TagNetworkSerialization.java:75-83`):
/// map of tag Identifier → VAR_INT id list. Wire shape: varint(registries)
/// + per registry: string + varint(tags) + per tag: string + varint(ids) +
/// id varints.
fn decode_update_tags(r: &mut Rd) -> Vec<(String, Vec<(String, Vec<i32>)>)> {
    let nreg = r.varint().expect("registry count");
    let mut out = Vec::new();
    for _ in 0..nreg.max(0) {
        let registry = r.string().expect("tag registry key");
        let ntags = r.varint().expect("tag count");
        let mut tags = Vec::new();
        for _ in 0..ntags.max(0) {
            let tag = r.string().expect("tag key");
            let nids = r.varint().expect("tag id count");
            let mut ids = Vec::new();
            for _ in 0..nids.max(0) {
                ids.push(r.varint().expect("tag member id"));
            }
            tags.push((tag, ids));
        }
        out.push((registry, tags));
    }
    out
}

/// VANILLA: `ServerConfigurationPacketListenerImpl.startConfiguration`
/// (`ServerConfigurationPacketListenerImpl.java:84-102`): FIRST
/// `ClientboundCustomPayloadPacket(new BrandPayload(this.server.getServerModName()))`
/// with `getServerModName()` = `"vanilla"` (`MinecraftServer.java:1332-1334`);
/// ServerLinks packet skipped when empty — dedicated server default
/// `bug-report-link` is `""` (`DedicatedServerProperties.java:65`) so
/// `createServerLinks` returns `ServerLinks.EMPTY`
/// (`DedicatedServer.java:908-914`, `ServerLinks.java:17,21-23`); then
/// `ClientboundUpdateEnabledFeaturesPacket` with
/// `FeatureFlags.REGISTRY.toNames(worldData.enabledFeatures())` where a fresh
/// world uses `WorldDataConfiguration.DEFAULT` = `FeatureFlags.DEFAULT_FLAGS`
/// = `VANILLA_SET` = {VANILLA} (`WorldDataConfiguration.java:11-17`,
/// `FeatureFlags.java:43-48`); then the queued `SynchronizeRegistriesTask`
/// starts by sending `ClientboundSelectKnownPacks(knownPacks)`
/// (`SynchronizeRegistriesTask.java:32-34`) with the core pack
/// `KnownPack.vanilla("core")` = (`minecraft`,`core`,
/// `SharedConstants.getCurrentVersion().id()`=`"26.3"`)
/// (`BuiltInPackSource.java:28`, `KnownPack.java:13-15`; version id from the
/// same-build manifest `.tools/mc-26.3/versions/26.3/26.3.json` `id`).
/// PATH: LOGIN_ACKNOWLEDGED → configuration listener → startConfiguration →
/// send order brand → (links skipped) → features → task start packs.
/// EXPECT: the first three Configuration packets, in order:
/// `CUSTOM_PAYLOAD`(0x01) identifier `"minecraft:brand"` + utf `"vanilla"`
/// (`BrandPayload.java:9-19`, `ClientboundCustomPayloadPacket.java:24-26`
/// CONFIG codec writes the type Identifier then the payload),
/// `UPDATE_ENABLED_FEATURES`(0x0d) count 1 `["minecraft:vanilla"]`
/// (`ClientboundUpdateEnabledFeaturesPacket.java:15`),
/// `SELECT_KNOWN_PACKS`(0x0f) count 1 `[minecraft:core:26.3]`.
/// WHY: startConfiguration sends brand unconditionally at :85; features are
/// a `Set<Identifier>` collection (varint count then STRING_UTF8 members,
/// `Identifier.java:21`); a non-empty link list would occupy position 2, so
/// observing features at position 2 also proves the empty-links skip.
/// DETECTS: missing brand payload, brand sent after features/packs, wrong
/// brand string, wrong feature set, unexpected ServerLinks packet.
/// LIMITS: fresh world (no datapacks, default `bug-report-link`); Track C
/// raw connection only.
#[tokio::test(start_paused = true)]
async fn config_start_sequence_brand_features_then_known_packs() {
    let s = Server::start(Spec::survival()).await;
    let mut conn = connect_raw_to_configuration(&s, "ConfStart").await;

    // 1st packet: brand custom payload, sent first by startConfiguration:85.
    let p = read_config(&mut conn, "brand CUSTOM_PAYLOAD").await;
    let mut r = Rd::new(&p);
    let id = r.varint().unwrap();
    assert_eq!(
        id,
        vanilla::configuration_cb::CUSTOM_PAYLOAD,
        "vanilla sends BrandPayload as the FIRST configuration packet \
         (startConfiguration:85); first id seen was {id} — SmolMC omits the \
         brand payload entirely (crates/sessions/src/lib.rs configure() \
         sends enabled_features+select_known_packs only)"
    );
    assert_eq!(
        r.identifier().unwrap(),
        "minecraft:brand",
        "brand payload identifier"
    );
    assert_eq!(r.string().unwrap(), "vanilla", "BrandPayload brand string");
    r.finish().unwrap();

    // 2nd packet: enabled features (position 2 also proves ServerLinks was
    // skipped: an empty link list sends nothing, DedicatedServer.java:908-914).
    let p = read_config(&mut conn, "UPDATE_ENABLED_FEATURES").await;
    let mut r = Rd::new(&p);
    assert_eq!(
        r.varint().unwrap(),
        vanilla::configuration_cb::UPDATE_ENABLED_FEATURES
    );
    let count = r.varint().unwrap();
    let mut features = Vec::new();
    for _ in 0..count.max(0) {
        features.push(r.identifier().unwrap());
    }
    r.finish().unwrap();
    assert_eq!(
        features,
        vec!["minecraft:vanilla".to_string()],
        "enabled features must be exactly [minecraft:vanilla] \
         (WorldDataConfiguration.DEFAULT → FeatureFlags.DEFAULT_FLAGS = \
         VANILLA_SET)"
    );

    // 3rd packet: the first queued task's ClientboundSelectKnownPacks.
    let p = read_config(&mut conn, "SELECT_KNOWN_PACKS").await;
    let mut r = Rd::new(&p);
    assert_eq!(
        r.varint().unwrap(),
        vanilla::configuration_cb::SELECT_KNOWN_PACKS
    );
    let count = r.varint().unwrap();
    let mut packs = Vec::new();
    for _ in 0..count.max(0) {
        packs.push((
            r.string().unwrap(),
            r.string().unwrap(),
            r.string().unwrap(),
        ));
    }
    r.finish().unwrap();
    assert_eq!(
        packs,
        vec![(
            "minecraft".to_string(),
            "core".to_string(),
            "26.3".to_string()
        )],
        "requested known packs must be [minecraft:core:26.3]"
    );
}

/// One mismatch row of `known_pack_mismatch_still_syncs`: reply to
/// `SELECT_KNOWN_PACKS` with `reply`, then assert the vanilla continuation.
/// VANILLA `SynchronizeRegistriesTask.handleResponse:45-52`: a response
/// unequal to `requestedPacks` sends registries with the EMPTY negotiated
/// set (`Set.of()`), so `packRegistry` (`RegistrySynchronization.java:44-52`)
/// cannot skip contents (`canSkipContents` false for every entry) and each
/// `PackedRegistryEntry` carries `Optional.of(encodedElement)`; the task then
/// finishes normally and configuration continues
/// (`handleSelectKnownPacks:155-156`). SmolMC instead rejects the mismatch
/// (`protocol-777/src/login.rs:159-177` exact match,
/// `sessions/src/lib.rs` configure() error path) and closes.
async fn mismatch_still_syncs(name: &str, reply: &[(&str, &str, &str)]) {
    let s = Server::start(Spec::survival()).await;
    let mut conn = connect_raw_to_configuration(&s, name).await;

    // Consume the start sequence up to SELECT_KNOWN_PACKS.
    loop {
        let p = read_config(&mut conn, "config packet before SELECT_KNOWN_PACKS").await;
        let mut r = Rd::new(&p);
        let id = r.varint().unwrap();
        if id == vanilla::configuration_cb::SELECT_KNOWN_PACKS {
            break;
        }
    }
    conn.outbound.send(&known_packs_reply(reply)).await.unwrap();

    // Phase A (prompt): the mismatch registry batch with FULL contents.
    let mut registry_keys: Vec<String> = Vec::new();
    let mut tags_seen = false;
    for _ in 0..64 {
        let p = read_config(&mut conn, "mismatch registry batch").await;
        let mut r = Rd::new(&p);
        let id = r.varint().unwrap();
        match id {
            vanilla::configuration_cb::REGISTRY_DATA => {
                let (registry, entries) = decode_registry_data(&mut r);
                r.finish().unwrap();
                // Mismatch ⇒ empty negotiated set ⇒ `canSkipContents` false
                // for every entry (`RegistrySynchronization.java:44-52`), so
                // each entry MUST carry `Optional.of(encodedElement)`.
                for (name, data) in &entries {
                    assert!(
                        data.is_some(),
                        "mismatch reply must yield FULL registry contents: \
                         entry {name} of {registry} has skipped data \
                         (vanilla sends Optional.of(encodedElement) when the \
                         negotiated set is empty, SynchronizeRegistriesTask.java:49)"
                    );
                }
                registry_keys.push(registry);
            }
            vanilla::configuration_cb::UPDATE_TAGS => {
                let _ = decode_update_tags(&mut r);
                r.finish().unwrap();
                tags_seen = true;
                break;
            }
            vanilla::configuration_cb::DISCONNECT => {
                let text = r.text().unwrap();
                panic!(
                    "vanilla continues configuration after a known-pack \
                     mismatch (SynchronizeRegistriesTask.java:45-52 sends \
                     registries with the empty negotiated set); SmolMC \
                     disconnected instead: {:?}",
                    text.plain()
                );
            }
            _ => {}
        }
    }
    assert!(
        !registry_keys.is_empty(),
        "vanilla sends registry data after a known-pack mismatch; SmolMC \
         closed the connection without any packet (defect: mismatch reject \
         in login.rs:159-177 / lib.rs configure())"
    );
    assert_eq!(
        registry_keys, SYNCHRONIZED_REGISTRIES,
        "mismatch continuation must sync all 32 synchronized registries in \
         SYNCHRONIZED_REGISTRIES order"
    );
    assert!(tags_seen, "UPDATE_TAGS must follow the registries (:42)");

    // Phase B (bounded): drive PrepareSpawn with virtual ticks, then the
    // chain must reach FINISH_CONFIGURATION and Play LOGIN.
    s.tick(50).await;
    let mut finish_seen = false;
    for _ in 0..16 {
        let p = read_config(&mut conn, "continuation after mismatch").await;
        let mut r = Rd::new(&p);
        let id = r.varint().unwrap();
        if id == vanilla::configuration_cb::FINISH_CONFIGURATION {
            r.finish().unwrap();
            finish_seen = true;
            break;
        }
        assert_ne!(
            id,
            vanilla::configuration_cb::DISCONNECT,
            "vanilla continues configuration after a known-pack mismatch; \
             got DISCONNECT instead"
        );
    }
    assert!(
        finish_seen,
        "configuration must continue to FINISH_CONFIGURATION after a \
         mismatch (task finishes normally, handleSelectKnownPacks:156)"
    );

    // Client acknowledges; vanilla then binds the play protocol and spawns
    // (`handleConfigurationFinished:166-190`) → first Play packet is LOGIN.
    conn.outbound
        .send(&Wr::packet(vanilla::configuration_sb::FINISH_CONFIGURATION).0)
        .await
        .unwrap();
    s.tick(100).await;
    let p = read_config(&mut conn, "Play LOGIN after mismatch continuation").await;
    let mut r = Rd::new(&p);
    assert_eq!(
        r.varint().unwrap(),
        vanilla::play_cb::LOGIN,
        "mismatch continuation must reach Play (ClientboundLogin)"
    );
}

/// VANILLA: `SynchronizeRegistriesTask.handleResponse`
/// (`SynchronizeRegistriesTask.java:45-52`): `acceptedPacks.equals(requestedPacks)`
/// false → `sendRegistries(connection, Set.of())` — registries with the EMPTY
/// negotiated set and the FULL tag network (:36-43) — and configuration
/// CONTINUES (no exception; `handleSelectKnownPacks:155-156` finishes the
/// task normally). Contents are therefore always present on mismatch
/// (`RegistrySynchronization.packRegistry:44-52`: `canSkipContents` requires
/// the entry's known pack to be in the negotiated set).
/// PATH: client replies with a pack list ≠ `[minecraft:core:26.3]` →
/// handleResponse → sendRegistries(Set.of()) → 32 REGISTRY_DATA (contents
/// present) + UPDATE_TAGS → PrepareSpawn → JoinWorld (cb FINISH_CONFIGURATION)
/// → client FINISH_CONFIGURATION → Play LOGIN.
/// EXPECT: two mismatch rows (wrong version; extra pack) each keep the
/// connection alive through the full chain.
/// WHY: `List.equals` is order/content-exact; any inequality takes the
/// `Set.of()` branch at :49.
/// DETECTS: SmolMC's exact-match reject-and-close
/// (`login.rs:159-177` + configure() error path) reported as a defect;
/// contents-skipped-on-mismatch regressions.
/// LIMITS: Track C raw connection; fresh server; no stock witness exists for
/// configuration mismatch (parent brief).
#[tokio::test(start_paused = true)]
async fn known_pack_mismatch_still_syncs_registries_and_continues() {
    // Row 1: version differs from the requested core pack version.
    mismatch_still_syncs("ConfMis1", &[("minecraft", "core", "99.0")]).await;
    // Row 2: the correct pack plus an unknown extra pack (list inequality).
    mismatch_still_syncs(
        "ConfMis2",
        &[("minecraft", "core", "26.3"), ("minecraft", "extra", "1.0")],
    )
    .await;
}

/// VANILLA: matching negotiation. `handleResponse:46-47` →
/// `sendRegistries(connection, Set.copyOf(requestedPacks))` = {core:26.3};
/// every vanilla entry's `RegistrationInfo.knownPackInfo()` is
/// `KnownPack.vanilla("core")` (entries loaded from the built-in vanilla data
/// pack, `ServerPacksSource.java:28` + `BuiltInPackSource.java:28`), which is
/// in the negotiated set, so `packRegistry:44-52` skips contents: each
/// `PackedRegistryEntry` = Identifier + `Optional.empty`
/// (`RegistrySynchronization.java:86`). All 32 `SYNCHRONIZED_REGISTRIES`
/// (`RegistryDataLoader.java:101`) are emitted in list order.
/// `UPDATE_TAGS` = `TagNetworkSerialization.serializeTagsToNetwork`
/// (`SynchronizeRegistriesTask.java:42`, `TagNetworkSerialization.java:29-35`)
/// over `networkSafeRegistries` (`RegistrySynchronization.java:73-78`:
/// WORLD-and-above ∩ `SYNCHRONIZED_REGISTRIES` (:63-70, :24) plus the
/// `BuiltInRegistries`-based STATIC layer, `RegistryLayer.java:13,17-18`),
/// empty payloads filtered (:32-34). Datapack-only registries are excluded:
/// `villager_trade` is in `WORLD_REGISTRIES` (`RegistryDataLoader.java:98`)
/// but NOT in `SYNCHRONIZED_REGISTRIES` (:101) and NOT registered in
/// `BuiltInRegistries` ⇒ it can never appear in this packet (likewise
/// `worldgen/feature`, `worldgen/structure`, `worldgen/world_preset`,
/// `worldgen/flat_level_generator_preset`). The key set is therefore exactly
/// the 15 (BuiltIn ∪ SYNCHRONIZED) registries owning ≥1 tag file under
/// `unz/data/minecraft/tags/` — see `NETWORK_SAFE_TAG_REGISTRIES` for the
/// per-registry derivation; the same-build generator's filter
/// (`scripts/inventory_registry_names.py:43-45`) agrees. STATIC-layer
/// registries carry the same-build tag files (loaded at `WorldLoader.java:36`,
/// applied by `ReloadableServerResources.updateComponentsAndStaticRegistryTags:82-85`).
/// `fluid/water.json` lists exactly 2 values (`minecraft:water`,
/// `minecraft:flowing_water`), both registered, and `serializeToNetwork:37-55`
/// emits one runtime id per tag member — positive evidence the tag inventory
/// loaded.
/// PATH: matching reply → sendRegistries(all packs) → contents skipped →
/// tag network map.
/// EXPECT: 32 REGISTRY_DATA packets in SYNCHRONIZED order, every entry data
/// absent; UPDATE_TAGS key set EQUALS the 15 network-safe keys exactly (no
/// missing key, no extra key — `minecraft:villager_trade` must NOT appear);
/// tag `minecraft:water` of `minecraft:fluid` has exactly 2 member ids.
/// WHY: contents skip is per-entry and pack-driven; the negotiated set equals
/// the requested core pack on match. The tag key set is
/// (BuiltIn ∪ SYNCHRONIZED) ∩ tag-file-owning registries; every one of the
/// 15 owns ≥1 tag file in the same-build data.
/// DETECTS: missing synchronized registries, contents sent on match, missing
/// OR EXTRA tag registries (e.g. datapack-only villager_trade or a worldgen
/// preset tag leaking in), wrong water membership count.
/// LIMITS: fresh server, empty datapacks dir; entry NAME sets per registry
/// are not asserted (exact vanilla registry contents would need a datagen
/// run); exact tag member ids are not asserted (runtime registry ids);
/// Track C raw connection.
#[tokio::test(start_paused = true)]
async fn registry_data_payload_shape_matches_vanilla_sync() {
    let s = Server::start(Spec::survival()).await;
    let mut conn = connect_raw_to_configuration(&s, "ConfShape").await;

    loop {
        let p = read_config(&mut conn, "config packet before SELECT_KNOWN_PACKS").await;
        let mut r = Rd::new(&p);
        let id = r.varint().unwrap();
        if id == vanilla::configuration_cb::SELECT_KNOWN_PACKS {
            break;
        }
    }
    conn.outbound
        .send(&known_packs_reply(&[("minecraft", "core", "26.3")]))
        .await
        .unwrap();

    let mut registry_keys: Vec<String> = Vec::new();
    let mut tags: Vec<(String, Vec<(String, Vec<i32>)>)> = Vec::new();
    for _ in 0..64 {
        let p = read_config(&mut conn, "match registries/tags").await;
        let mut r = Rd::new(&p);
        let id = r.varint().unwrap();
        match id {
            vanilla::configuration_cb::REGISTRY_DATA => {
                let (registry, entries) = decode_registry_data(&mut r);
                r.finish().unwrap();
                for (name, data) in &entries {
                    assert!(
                        data.is_none(),
                        "matching negotiation must skip contents for entry \
                         {name} of {registry} (packRegistry:44-52: known \
                         core pack is in the negotiated set → \
                         Optional.empty); got present NBT"
                    );
                }
                registry_keys.push(registry);
            }
            vanilla::configuration_cb::UPDATE_TAGS => {
                tags = decode_update_tags(&mut r);
                r.finish().unwrap();
                break;
            }
            vanilla::configuration_cb::DISCONNECT => {
                let text = r.text().unwrap();
                panic!("unexpected disconnect: {:?}", text.plain());
            }
            _ => {}
        }
    }
    assert_eq!(
        registry_keys,
        SYNCHRONIZED_REGISTRIES.to_vec(),
        "vanilla emits exactly the 32 SYNCHRONIZED_REGISTRIES in source \
         order (RegistryDataLoader.java:101)"
    );

    // Exact network-safe key set (vanilla builds the map from unordered
    // hash collections, TagNetworkSerialization.java:30-35 → compare
    // order-insensitively).
    let mut keys: Vec<&str> = tags.iter().map(|(k, _)| k.as_str()).collect();
    keys.sort_unstable();
    let mut expected = NETWORK_SAFE_TAG_REGISTRIES.to_vec();
    expected.sort_unstable();
    assert_eq!(
        keys, expected,
        "UPDATE_TAGS key set must equal exactly the 15 network-safe registries \
         ((BuiltIn ∪ SYNCHRONIZED) ∩ tag-file owners; datapack-only registries \
         like villager_trade cannot appear, RegistrySynchronization.java:63-78)"
    );
    let fluid = tags
        .iter()
        .find(|(k, _)| k == "minecraft:fluid")
        .expect("minecraft:fluid in tag network");
    let water = fluid
        .1
        .iter()
        .find(|(t, _)| t == "minecraft:water")
        .expect("minecraft:water tag");
    assert_eq!(
        water.1.len(),
        2,
        "fluid tag minecraft:water must carry exactly the 2 registered \
         members of unz/data/minecraft/tags/fluid/water.json \
         (minecraft:water, minecraft:flowing_water)"
    );
}

/// VANILLA: double `ServerboundSelectKnownPacks`. The second reply still
/// passes the `synchronizeRegistriesTask == null` guard (the field is never
/// cleared, `ServerConfigurationPacketListenerImpl.java:54,152-153`), so
/// `handleResponse` re-sends the full registry + tag batch (:45-52), then
/// `finishCurrentTask(SynchronizeRegistriesTask.TYPE)` throws
/// `IllegalStateException("Unexpected request for task finish, current task:
/// prepare_spawn, requested: synchronize_registries")` (:236-242; the first
/// reply already advanced `currentTask` to `prepare_spawn` via
/// `startNextTask:216-233`; `ConfigurationTask.Type.toString` returns the id,
/// `ConfigurationTask.java:16-21`; PrepareSpawnTask.java:34).
/// `Connection.exceptionCaught:110-153` turns the ISE into
/// `disconnect.genericReason` + `"Internal Exception: " + cause` and sends
/// `ClientboundDisconnectPacket` (first fault, CLIENTBOUND sending,
/// `sendLoginDisconnect` false in Configuration: `Connection.java:75,133-141,255`).
/// PATH: reply1 → registries+tags → prepare_spawn current; reply2 → resend →
/// ISE → DISCONNECT packet.
/// EXPECT: after the second reply exactly 32 REGISTRY_DATA + 1 UPDATE_TAGS
/// re-send, then DISCONNECT (id 2) whose reason plain() is
/// `disconnect.genericReason[Internal Exception: java.lang.IllegalStateException:
/// Unexpected request for task finish, current task: prepare_spawn,
/// requested: synchronize_registries]`.
/// WHY: `handleResponse` runs before the throwing `finishCurrentTask`
/// (:155-156), so the resend is observable; Java `Throwable.toString()` =
/// class name + ": " + message.
/// DETECTS: SmolMC's silent bounded-loop error close (no DISCONNECT packet),
/// wrong task-type strings, wrong reason key/argument.
/// LIMITS: Track C; no ticks between replies (no KeepAlive interference;
/// 15000 ms real-time window unreached). Observed secondary divergence
/// (documented, not asserted): SmolMC emits cb FINISH_CONFIGURATION (id 3)
/// directly after the tag packet, while vanilla sends it only from
/// `JoinWorldTask.start` after PrepareSpawn finished
/// (`ServerConfigurationPacketListenerImpl.java:104-109`,
/// `JoinWorldTask.java:16`); the drain skips it so the DISCONNECT assertion
/// decides.
#[tokio::test(start_paused = true)]
async fn out_of_order_double_select_known_packs_rejected_with_generic_reason() {
    let s = Server::start(Spec::survival()).await;
    let mut conn = connect_raw_to_configuration(&s, "ConfDouble").await;

    loop {
        let p = read_config(&mut conn, "config packet before SELECT_KNOWN_PACKS").await;
        let mut r = Rd::new(&p);
        let id = r.varint().unwrap();
        if id == vanilla::configuration_cb::SELECT_KNOWN_PACKS {
            break;
        }
    }
    let reply = known_packs_reply(&[("minecraft", "core", "26.3")]);
    conn.outbound.send(&reply).await.unwrap();

    // First batch: 32 registries + tags (contents skipped: matching reply).
    let mut first_batch = 0;
    for _ in 0..64 {
        let p = read_config(&mut conn, "first registry batch").await;
        let mut r = Rd::new(&p);
        let id = r.varint().unwrap();
        if id == vanilla::configuration_cb::UPDATE_TAGS {
            first_batch += 1;
            break;
        }
        assert_eq!(
            id,
            vanilla::configuration_cb::REGISTRY_DATA,
            "unexpected packet id {id} in first batch"
        );
        first_batch += 1;
    }
    assert_eq!(first_batch, 33, "32 registries + 1 UPDATE_TAGS");

    // Second reply: resend then ISE → genericReason DISCONNECT packet.
    conn.outbound.send(&reply).await.unwrap();
    let mut resent_registries = 0;
    let mut resent_tags = 0;
    let mut early_finish = 0;
    let mut disconnect = None;
    for _ in 0..64 {
        let p = read_config(&mut conn, "second batch / disconnect").await;
        let mut r = Rd::new(&p);
        let id = r.varint().unwrap();
        match id {
            vanilla::configuration_cb::REGISTRY_DATA => resent_registries += 1,
            vanilla::configuration_cb::UPDATE_TAGS => resent_tags += 1,
            // Vanilla cannot emit FINISH_CONFIGURATION before PrepareSpawn
            // finished (JoinWorldTask.start sends it, JoinWorldTask.java:16;
            // no ticks happened), but SmolMC sends it directly after the tag
            // packet (secondary divergence, recorded). Skip so the deciding
            // assertion below stays the DISCONNECT packet.
            vanilla::configuration_cb::FINISH_CONFIGURATION => {
                r.finish().unwrap();
                early_finish += 1;
            }
            vanilla::configuration_cb::DISCONNECT => {
                disconnect = Some(r.text().expect("reason").plain());
                break;
            }
            _ => panic!("unexpected packet id {id} in second batch"),
        }
    }
    assert_eq!(
        (resent_registries, resent_tags, early_finish),
        (32, 1, 0),
        "vanilla re-sends the full registry + tag batch (and nothing else) \
         before the ISE (handleResponse runs before finishCurrentTask, \
         :155-156); FINISH_CONFIGURATION cannot appear yet (JoinWorldTask \
         has not started)"
    );
    expect_generic_reason_disconnect_from_plain(
        disconnect,
        "disconnect.genericReason[Internal Exception: java.lang.IllegalStateException: \
         Unexpected request for task finish, current task: prepare_spawn, \
         requested: synchronize_registries]",
    );
}

/// Asserts an already-decoded DISCONNECT reason renders exactly as vanilla.
fn expect_generic_reason_disconnect_from_plain(got: Option<String>, expected: &str) {
    let plain = got.unwrap_or_else(|| {
        panic!(
            "vanilla sends ClientboundDisconnectPacket with genericReason; \
             SmolMC closed the connection without any packet (bounded-loop \
             error close)"
        )
    });
    assert_eq!(plain, expected, "genericReason payload mismatch");
}

/// VANILLA: early `ServerboundFinishConfigurationPacket` while
/// `SynchronizeRegistriesTask` is the current task.
/// `handleConfigurationFinished:166-168` calls
/// `finishCurrentTask(JoinWorldTask.TYPE)`; `finishCurrentTask:236-242`
/// compares against `currentTask.type()` = `synchronize_registries`
/// (`SynchronizeRegistriesTask.java:22`) vs requested `join_world`
/// (`JoinWorldTask.java:10`) → `IllegalStateException("Unexpected request for
/// task finish, current task: synchronize_registries, requested: join_world")`
/// → `Connection.exceptionCaught:110-153` → `disconnect.genericReason`
/// DISCONNECT packet (same path as the double-pack row).
/// PATH: client sends FINISH_CONFIGURATION before any pack reply → ISE →
/// DISCONNECT packet; no registries are sent (the sync task never finished).
/// EXPECT: DISCONNECT (id 2) with plain()
/// `disconnect.genericReason[Internal Exception: java.lang.IllegalStateException:
/// Unexpected request for task finish, current task: synchronize_registries,
/// requested: join_world]`.
/// WHY: task-finish requests are validated against the CURRENT task type only.
/// DETECTS: SmolMC's silent close on an out-of-order FINISH_CONFIGURATION
/// (configure() rejects unknown pre-ack ids), wrong task strings.
/// LIMITS: Track C; the offending packet is sent immediately after
/// SELECT_KNOWN_PACKS, before any reply.
#[tokio::test(start_paused = true)]
async fn out_of_order_early_finish_configuration_rejected_with_generic_reason() {
    let s = Server::start(Spec::survival()).await;
    let mut conn = connect_raw_to_configuration(&s, "ConfEarlyFin").await;

    loop {
        let p = read_config(&mut conn, "config packet before SELECT_KNOWN_PACKS").await;
        let mut r = Rd::new(&p);
        let id = r.varint().unwrap();
        if id == vanilla::configuration_cb::SELECT_KNOWN_PACKS {
            break;
        }
    }
    conn.outbound
        .send(&Wr::packet(vanilla::configuration_sb::FINISH_CONFIGURATION).0)
        .await
        .unwrap();

    let p = read_config(&mut conn, "DISCONNECT after early FINISH_CONFIGURATION").await;
    let mut r = Rd::new(&p);
    let id = r.varint().unwrap();
    assert_eq!(
        id,
        vanilla::configuration_cb::DISCONNECT,
        "vanilla answers the early FINISH_CONFIGURATION with a \
         ClientboundDisconnectPacket (genericReason); SmolMC closed silently"
    );
    let text = r.text().expect("reason");
    r.finish().unwrap();
    assert_eq!(text.translate_key(), Some("disconnect.genericReason"));
    assert_eq!(
        text.plain(),
        "disconnect.genericReason[Internal Exception: java.lang.IllegalStateException: \
         Unexpected request for task finish, current task: synchronize_registries, \
         requested: join_world]",
        "genericReason payload mismatch"
    );
}
