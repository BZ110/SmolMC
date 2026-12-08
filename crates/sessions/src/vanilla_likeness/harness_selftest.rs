//! Harness self-tests: verify fixtures and the deterministic clock work.
//! These guard the test infrastructure, not vanilla parity.
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Server, Spec};
use crate::vanilla_likeness::vanilla;

/// The loaded crossbow uses a list of templates (item before count), while
/// the outer optional stack starts with count. Preserve nested patches.
#[test]
fn harness_reads_charged_projectile_templates() {
    use crate::vanilla_likeness::harness::codec::{Rd, Wr};
    use crate::vanilla_likeness::harness::packets::{Component, Stack, read_stack};

    let charged = vanilla::component_id("charged_projectiles");
    let potion = vanilla::component_id("potion_contents");
    let intangible = vanilla::component_id("intangible_projectile");
    let arrow = vanilla::item_id("arrow");
    let tipped = vanilla::item_id("tipped_arrow");
    let mut wire = Wr::default();
    wire.varint(1)
        .varint(vanilla::item_id("crossbow"))
        .varint(1)
        .varint(0)
        .varint(charged)
        .varint(2)
        .varint(arrow)
        .varint(1)
        .varint(0)
        .varint(0)
        .varint(tipped)
        .varint(1)
        .varint(2)
        .varint(0)
        .varint(intangible)
        .raw(&[0x0a, 0x00])
        .varint(potion)
        .bool(false)
        .bool(true)
        .i32(0x123456)
        .varint(0)
        .bool(false)
        .varint(0);
    let mut reader = Rd::new(&wire.0);
    let crossbow = read_stack(&mut reader).unwrap();
    let templates = vec![
        Stack {
            item: arrow,
            count: 1,
            ..Stack::default()
        },
        Stack {
            item: tipped,
            count: 1,
            components: vec![
                (intangible, Component::Unit),
                (
                    potion,
                    Component::Potion {
                        potion: None,
                        color: Some(0x123456),
                        effects: 0,
                        name: None,
                    },
                ),
            ],
            removed: vec![],
        },
    ];
    assert_eq!(crossbow.name(), "crossbow");
    assert_eq!(
        crossbow.components,
        [(charged, Component::ChargedProjectiles(templates))]
    );
    assert!(read_stack(&mut reader).unwrap().is_empty());
    reader.finish().unwrap();
}

/// `DyedItemColor.STREAM_CODEC` is a big-endian int inside a component patch.
/// The following stack's leading zero must remain available to the reader.
#[test]
fn harness_reads_dyed_color_inside_a_stack_patch() {
    use crate::vanilla_likeness::harness::codec::{Rd, Wr};
    use crate::vanilla_likeness::harness::packets::{Component, read_stack};

    let component = vanilla::component_id("dyed_color");
    let mut wire = Wr::default();
    wire.varint(1)
        .varint(vanilla::item_id("leather_chestplate"))
        .varint(1)
        .varint(0)
        .varint(component)
        .raw(&[0x00, 0xAD, 0x53, 0x98, 0x00]);
    let mut reader = Rd::new(&wire.0);
    let chestplate = read_stack(&mut reader).unwrap();
    assert_eq!(chestplate.name(), "leather_chestplate");
    assert_eq!(chestplate.count, 1);
    assert_eq!(
        chestplate.components,
        [(component, Component::DyedColor(0xAD5398))]
    );
    assert!(chestplate.removed.is_empty());
    assert!(read_stack(&mut reader).unwrap().is_empty());
    reader.finish().unwrap();
}

/// `EntityDataSerializers.PARTICLES` is a VarInt-counted list of registry
/// particles. An entity-effect color uses a four-byte ARGB payload.
#[test]
fn harness_reads_particle_metadata_and_the_following_value() {
    use crate::vanilla_likeness::harness::codec::{Rd, Wr};
    use crate::vanilla_likeness::harness::packets::{MetaValue, Particle, decode};

    let serializers = vanilla::ENTITY_DATA_SERIALIZERS;
    let id = |name| serializers.iter().position(|entry| *entry == name).unwrap() as i32;
    let mut wire = Wr::default();
    wire.varint(27)
        .u8(10)
        .varint(id("PARTICLES"))
        .varint(2)
        .varint(vanilla::particle("entity_effect"))
        .raw(&[0xff, 0x32, 0x54, 0x76])
        .varint(vanilla::particle("smoke"))
        .u8(11)
        .varint(id("BOOLEAN"))
        .bool(true)
        .u8(0xff);
    let mut reader = Rd::new(&wire.0);
    assert_eq!(
        decode(vanilla::play_cb::SET_ENTITY_DATA, &mut reader).unwrap(),
        Cb::EntityData {
            id: 27,
            values: vec![
                (
                    10,
                    MetaValue::Particles(vec![
                        Particle {
                            kind: vanilla::particle("entity_effect"),
                            block_state: None,
                            item: None,
                            data: vec![0xff, 0x32, 0x54, 0x76]
                        },
                        Particle {
                            kind: vanilla::particle("smoke"),
                            block_state: None,
                            item: None,
                            data: vec![]
                        },
                    ])
                ),
                (11, MetaValue::Bool(true)),
            ],
        }
    );
    reader.finish().unwrap();
}

/// `ServerboundPlayerActionPacket.Action` in the 26.3 archive has a
/// direction-change action between START and ABORT. Verify the encoded
/// action byte as well as the packet tail so old ordinals cannot silently
/// invoke another mechanic in a parity case.
#[test]
fn harness_player_action_ordinals_match_26_3_wire() {
    use crate::vanilla_likeness::harness::packets::out;

    let actions = [
        (out::START_DESTROY_BLOCK, 0),
        (out::CHANGE_DESTROY_DIRECTION, 1),
        (out::ABORT_DESTROY_BLOCK, 2),
        (out::STOP_DESTROY_BLOCK, 3),
        (out::DROP_ALL_ITEMS, 4),
        (out::DROP_ITEM, 5),
        (out::RELEASE_USE_ITEM, 6),
        (out::SWAP_ITEM_WITH_OFFHAND, 7),
        (out::STAB, 8),
    ];
    for (action, ordinal) in actions {
        let mut expected = vec![vanilla::play_sb::PLAYER_ACTION as u8, ordinal];
        expected.extend_from_slice(&[0; 8]);
        expected.extend_from_slice(&[5, 0x81, 0x01]);
        assert_eq!(out::player_action(action, [0; 3], 5, 129), expected);
    }
}

/// Pretty diagnostics must keep the decoded packet and payload size without
/// dumping opaque payload bytes. `until` pretty-prints multiple events.
#[test]
fn harness_event_debug_preserves_raw_payload_without_dumping_it() {
    let event = crate::vanilla_likeness::harness::Event {
        tick: 7,
        seq: 11,
        id: vanilla::play_cb::LEVEL_CHUNK_WITH_LIGHT,
        pkt: Cb::Chunk {
            x: -1,
            z: 2,
            sections: crate::vanilla_likeness::harness::packets::Sections(vec![vec![0; 4096]; 24]),
        },
        raw: vec![0xab; 100_000],
    };
    let diagnostic = format!("{event:#?}");
    assert!(
        diagnostic.len() < 500,
        "{} bytes of debug text",
        diagnostic.len()
    );
    assert!(diagnostic.contains("raw_len: 100000") && diagnostic.contains("x: -1"));
    assert_eq!(event.raw, vec![0xab; 100_000]);
}

#[tokio::test(start_paused = true)]
async fn harness_fixture_inventory_syncs_to_client() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Alice").await;
    s.fixture_inventory(&a, &[(36, "stone", 64), (9, "oak_planks", 3)])
        .await;
    let st = a.st();
    assert_eq!(st.inventory.len(), 46);
    assert_eq!(
        (st.inventory[36].name(), st.inventory[36].count),
        ("stone", 64)
    );
    assert_eq!(
        (st.inventory[9].name(), st.inventory[9].count),
        ("oak_planks", 3)
    );
    assert!(
        st.inventory
            .iter()
            .enumerate()
            .all(|(i, s)| i == 36 || i == 9 || s.is_empty())
    );
}

#[tokio::test(start_paused = true)]
async fn harness_fixture_block_reaches_client() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Alice").await;
    assert_eq!(
        a.st().block([3, 63, 3]),
        Some(vanilla::default_state("grass_block"))
    );
    assert_eq!(a.st().block([3, 64, 3]), Some(0));
    s.fixture_block([3, 64, 3], "stone", &[]).await;
    s.tick(1).await;
    assert_eq!(
        a.st().block([3, 64, 3]),
        Some(vanilla::default_state("stone"))
    );
}

#[tokio::test(start_paused = true)]
async fn harness_tick_advances_exactly_one_tick() {
    let s = Server::start(Spec::survival()).await;
    let t0 = s.now();
    s.tick(7).await;
    assert_eq!(s.now() - t0, 7);
}

#[tokio::test(start_paused = true)]
async fn harness_two_clients_see_each_other() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Alice").await;
    let b = s.join("Bob").await;
    s.tick(5).await;
    let be = b.entity();
    let seen = a
        .st()
        .events
        .iter()
        .any(|e| matches!(e.pkt, Cb::AddEntity { id, .. } if id == be));
    assert!(seen, "Alice should receive an AddEntity for Bob");
    a.assert_healthy();
    b.assert_healthy();
}

/// The cached base must be indistinguishable from a fresh generation: same
/// chunk set and byte-identical encoded chunk packets (the exact bytes a
/// client receives), for every preset the harness can start.
#[test]
fn harness_cached_base_is_byte_identical_to_fresh_generation() {
    use crate::vanilla_likeness::harness::{cached_base, fresh_base};
    let biomes = crate::Service::biome_names().unwrap().len();
    let biome = *crate::Service::biome_names()
        .unwrap()
        .get("minecraft:plains")
        .unwrap();
    for preset in [
        smolmc_world::BuiltinPreset::Flat,
        smolmc_world::BuiltinPreset::Void,
        smolmc_world::BuiltinPreset::Islands,
    ] {
        let (cached, cached_spawn) = cached_base(preset);
        let (fresh, fresh_spawn) = fresh_base(preset);
        assert_eq!(cached_spawn, fresh_spawn, "{preset:?} spawn");
        assert_eq!(cached.bounds.min, fresh.bounds.min);
        assert_eq!(cached.bounds.max, fresh.bounds.max);
        assert_eq!(
            cached.chunks.keys().collect::<Vec<_>>(),
            fresh.chunks.keys().collect::<Vec<_>>(),
            "{preset:?} chunk set"
        );
        let a = smolmc_chunks::ImportedChunks::new(&cached, biome, biomes).unwrap();
        let b = smolmc_chunks::ImportedChunks::new(&fresh, biome, biomes).unwrap();
        for pos in cached.chunks.keys() {
            assert_eq!(
                a.packet(*pos),
                b.packet(*pos),
                "{preset:?} chunk {pos:?} encoding differs"
            );
        }
        // A second lookup returns the same shared allocation (cache is live).
        assert!(std::sync::Arc::ptr_eq(&cached, &cached_base(preset).0));
    }
}

/// Mutable state isolation: a block edit in one test server must not be
/// visible to a second server built from the same cached base, and must
/// not alter the cached base itself.
#[tokio::test(start_paused = true)]
async fn harness_cached_base_isolates_edits_between_servers() {
    let pos = [3, 64, 3];
    let s1 = Server::start(Spec::survival()).await;
    let a = s1.join("Alice").await;
    s1.fixture_block(pos, "stone", &[]).await;
    s1.tick(1).await;
    assert_eq!(a.st().block(pos), Some(vanilla::default_state("stone")));
    let (base, _) =
        crate::vanilla_likeness::harness::cached_base(smolmc_world::BuiltinPreset::Flat);
    assert_eq!(
        base.material(pos),
        smolmc_world::Material::Air,
        "edit leaked into the shared base"
    );
    let s2 = Server::start(Spec::survival()).await;
    let b = s2.join("Bob").await;
    assert_eq!(
        b.st().block(pos),
        Some(0),
        "edit from another server is visible"
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// Re-entrant ClientState locking (a guard alive while the same chain
/// locks again) must fail fast with the deadlock-guard panic, not hang.
#[tokio::test(start_paused = true)]
#[should_panic(expected = "HARNESS DEADLOCK GUARD")]
async fn harness_reentrant_client_lock_panics_instead_of_deadlocking() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Alice").await;
    let held = a.st();
    let _again = a.events_since(0); // would deadlock with Mutex::lock
    drop(held);
}

/// `until` on a condition the server never satisfies ends with a
/// diagnostic panic after exactly `max` ticks.
#[tokio::test(start_paused = true)]
#[should_panic(expected = "not reached within 5 ticks")]
async fn harness_until_is_bounded() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Alice").await;
    s.until(&a, 5, "impossible", |_| false).await;
}

/// The real-time deadline helper completes normally for a ready future and
/// does not leave its timer thread blocking shutdown.
#[tokio::test(start_paused = true)]
async fn harness_real_deadline_passes_through_ready_futures() {
    let v = crate::vanilla_likeness::harness::real_deadline(
        std::time::Duration::from_secs(5),
        "ready",
        async { 7 },
    )
    .await;
    assert_eq!(v, 7);
}

/// A future that never completes must hit the real-time deadline.
#[tokio::test(start_paused = true)]
#[should_panic(expected = "HARNESS TIMEOUT")]
async fn harness_real_deadline_fires_for_pending_futures() {
    crate::vanilla_likeness::harness::real_deadline(
        std::time::Duration::from_millis(200),
        "never",
        std::future::pending::<()>(),
    )
    .await;
}

/// `Server::settle()` must wait until any async terrain/lighting commit
/// (`pending_commit`) completes and its `BlockUpdate` + `BlockChangedAck`
/// packets arrive at the client before returning.
#[tokio::test(start_paused = true)]
async fn harness_settle_waits_for_async_block_commit() {
    use crate::vanilla_likeness::harness::packets::out;
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Alice").await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;
    for seq in 1..=3 {
        let pos = [2, 64, 0];
        s.fixture_block(pos, "torch", &[]).await;
        s.tick(1).await;
        assert_eq!(a.st().block(pos), Some(vanilla::default_state("torch")));
        let mark = a.mark();
        a.send(out::player_action(out::START_DESTROY_BLOCK, pos, 4, seq));
        s.settle().await;
        let ev = a.events_since(mark);
        assert!(
            ev.iter()
                .any(|e| matches!(e.pkt, Cb::BlockChangedAck { sequence } if sequence == seq)),
            "missing BlockChangedAck({seq}) after settle (iter {seq}); events:\n{}",
            crate::vanilla_likeness::harness::fmt_events(&ev)
        );
        assert_eq!(
            a.st().block(pos),
            Some(0),
            "torch must be broken to air before settle returns (iter {seq})"
        );
    }
    // Also verify a timed break (stone with diamond_pickaxe).
    s.fixture_inventory(&a, &[(36, "diamond_pickaxe", 1)]).await;
    let pos = [2, 64, 0];
    s.fixture_block(pos, "stone", &[]).await;
    s.tick(1).await;
    let mark = a.mark();
    a.send(out::player_action(out::START_DESTROY_BLOCK, pos, 4, 10));
    s.settle().await;
    s.tick(5).await;
    a.send(out::player_action(out::STOP_DESTROY_BLOCK, pos, 4, 11));
    s.settle().await;
    let ev = a.events_since(mark);
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::BlockChangedAck { sequence: 11 })),
        "missing BlockChangedAck(11) after settle for timed stone break; events:\n{}",
        crate::vanilla_likeness::harness::fmt_events(&ev)
    );
    assert_eq!(
        a.st().block(pos),
        Some(0),
        "stone must be broken to air before settle returns"
    );
    a.assert_healthy();
}

/// Verify newly added 26.3 wire encoders and clientbound UI/scoreboard/bossbar
/// decoders against `unz/` `STREAM_CODEC` layouts.
#[test]
fn harness_extended_26_3_codecs_match_wire_format() {
    use crate::vanilla_likeness::harness::codec::{Nbt, Rd, Wr};
    use crate::vanilla_likeness::harness::packets::{decode, out};

    let chat = out::chat("hello");
    assert_eq!(chat[0], vanilla::play_sb::CHAT as u8);
    assert_eq!(chat[1], 5);
    assert_eq!(&chat[2..7], b"hello");
    assert_eq!(chat.len(), 1 + 1 + 5 + 8 + 8 + 1 + 1 + 3 + 1);

    assert_eq!(
        out::player_abilities(true),
        vec![vanilla::play_sb::PLAYER_ABILITIES as u8, 2]
    );
    assert_eq!(
        out::player_abilities(false),
        vec![vanilla::play_sb::PLAYER_ABILITIES as u8, 0]
    );
    assert_eq!(
        out::creative_slot(36, None),
        vec![vanilla::play_sb::SET_CREATIVE_MODE_SLOT as u8, 0, 36, 0]
    );

    // Round-trip BossEvent ADD (op=0).
    let mut w = Wr::default();
    w.raw(&[0xaa; 16])
        .varint(0)
        .u8(8)
        .i16(4)
        .raw(b"Boss")
        .f32(0.5)
        .varint(2)
        .varint(0)
        .u8(0);
    let pkt = decode(vanilla::play_cb::BOSS_EVENT, &mut Rd::new(&w.0)).unwrap();
    assert!(matches!(
        pkt,
        Cb::BossEvent { op: 0, progress: Some(p), color: Some(2), overlay: Some(0), flags: Some(0), .. } if (p - 0.5).abs() < 1e-6
    ));

    // Round-trip SetObjective ADD (method=0, blank number format).
    let mut w = Wr::default();
    w.string("obj")
        .u8(0)
        .u8(8)
        .i16(3)
        .raw(b"Top")
        .varint(0)
        .bool(true)
        .varint(0);
    let pkt = decode(vanilla::play_cb::SET_OBJECTIVE, &mut Rd::new(&w.0)).unwrap();
    assert!(matches!(
        pkt,
        Cb::SetObjective { ref name, method: 0, render_type: Some(0), display: Some(_), .. } if name == "obj"
    ));

    // Round-trip SetTitleText.
    let mut w = Wr::default();
    w.u8(8).i16(2).raw(b"Hi");
    let pkt = decode(vanilla::play_cb::SET_TITLE_TEXT, &mut Rd::new(&w.0)).unwrap();
    assert_eq!(
        pkt,
        Cb::SetTitleText {
            text: crate::vanilla_likeness::harness::codec::Text(Nbt::String("Hi".into()))
        }
    );
}

fn synthetic(
    seq: usize,
    id: i32,
    pkt: Cb,
    raw: Vec<u8>,
) -> crate::vanilla_likeness::harness::Event {
    crate::vanilla_likeness::harness::Event {
        tick: 0,
        seq,
        id,
        pkt,
        raw,
    }
}

fn translated(key: &str, args: &[&str]) -> Cb {
    use crate::vanilla_likeness::harness::codec::{Nbt, Text};
    let mut fields = vec![("translate".to_owned(), Nbt::String(key.to_owned()))];
    if !args.is_empty() {
        fields.push((
            "with".to_owned(),
            Nbt::List(args.iter().map(|a| Nbt::String((*a).to_owned())).collect()),
        ));
    }
    // `sendFailure` wraps the message as `Component.empty().append(message)`.
    let wrapped = Nbt::Compound(vec![
        ("text".to_owned(), Nbt::String(String::new())),
        ("extra".to_owned(), Nbt::List(vec![Nbt::Compound(fields)])),
    ]);
    Cb::SystemChat {
        text: Text(wrapped),
        overlay: false,
    }
}

/// The operator gate accepts only the vanilla order for the player's own
/// entity and the OWNERS level: EntityEvent 28, then a Commands packet
/// (`PlayerList.sendPlayerPermissionLevel`). Near misses must not pass.
#[test]
fn harness_operator_gate_requires_own_owner_event_then_commands() {
    use crate::vanilla_likeness::harness::operator_gate_reached;
    let commands = vanilla::play_cb::COMMANDS;
    let ev = |seq, entity, event| {
        synthetic(
            seq,
            vanilla::play_cb::ENTITY_EVENT,
            Cb::EntityEvent { id: entity, event },
            vec![],
        )
    };
    let cmd = |seq| {
        synthetic(
            seq,
            commands,
            Cb::Other {
                id: commands,
                len: 0,
            },
            vec![],
        )
    };
    assert!(operator_gate_reached(&[ev(0, 7, 28), cmd(1)], 7));
    assert!(
        !operator_gate_reached(&[cmd(0), ev(1, 7, 28)], 7),
        "Commands before the event"
    );
    assert!(
        !operator_gate_reached(&[ev(0, 8, 28), cmd(1)], 7),
        "another entity's event"
    );
    assert!(
        !operator_gate_reached(&[ev(0, 7, 26), cmd(1)], 7),
        "GAMEMASTERS level, not the OWNERS default"
    );
    assert!(
        !operator_gate_reached(&[ev(0, 7, 28)], 7),
        "no Commands resend"
    );
    assert!(!operator_gate_reached(&[], 7));
}

/// Command feedback matching reads translation keys through the
/// `sendFailure` wrapper and requires a prefix match on SystemChat only.
#[test]
fn harness_command_feedback_matches_translated_system_chat_prefix() {
    use crate::vanilla_likeness::harness::system_chat_starts_with;
    let chat = synthetic(
        0,
        vanilla::play_cb::SYSTEM_CHAT,
        translated("commands.gamerule.set", &["pvp", "false"]),
        vec![],
    );
    assert!(system_chat_starts_with(
        &chat,
        "commands.gamerule.set[pvp,false]"
    ));
    assert!(!system_chat_starts_with(
        &chat,
        "commands.gamerule.set[pvp,true]"
    ));
    assert!(!system_chat_starts_with(&chat, "commands.gamerule.query"));
    let bare = synthetic(
        1,
        vanilla::play_cb::SYSTEM_CHAT,
        translated("commands.summon.failed.peaceful", &[]),
        vec![],
    );
    assert!(system_chat_starts_with(
        &bare,
        "commands.summon.failed.peaceful"
    ));
    let other = synthetic(
        2,
        vanilla::play_cb::GAME_EVENT,
        Cb::GameEvent {
            event: 3,
            param: 0.0,
        },
        vec![],
    );
    assert!(
        !system_chat_starts_with(&other, ""),
        "non-chat packets never match"
    );
}

/// `ClientboundChangeDifficultyPacket` is a `Difficulty` id varint then the
/// locked flag; the last packet wins.
#[test]
fn harness_last_difficulty_reads_latest_change_difficulty() {
    use crate::vanilla_likeness::harness::last_difficulty;
    let id = vanilla::play_cb::CHANGE_DIFFICULTY;
    let cd = |seq, d: u8| synthetic(seq, id, Cb::Other { id, len: 2 }, vec![d, 0]);
    assert_eq!(last_difficulty(&[]), None);
    assert_eq!(last_difficulty(&[cd(0, 1)]), Some(1));
    assert_eq!(last_difficulty(&[cd(0, 1), cd(1, 3)]), Some(3));
}

/// `WrittenBookContent.STREAM_CODEC` inside a stack patch: filterable title
/// (raw + absent filtered), author, generation varint, zero pages, resolved.
/// The following empty stack must still be readable.
#[test]
fn harness_reads_written_book_content_inside_a_stack_patch() {
    use crate::vanilla_likeness::harness::codec::{Rd, Wr};
    use crate::vanilla_likeness::harness::packets::{Component, read_stack};
    let component = vanilla::component_id("written_book_content");
    let mut wire = Wr::default();
    wire.varint(1)
        .varint(vanilla::item_id("written_book"))
        .varint(1)
        .varint(0)
        .varint(component)
        .string("Chronicle")
        .bool(false)
        .string("Alex")
        .varint(1)
        .varint(0)
        .bool(true)
        .varint(0);
    let mut reader = Rd::new(&wire.0);
    let book = read_stack(&mut reader).unwrap();
    assert_eq!(book.name(), "written_book");
    assert_eq!(
        book.components,
        [(
            component,
            Component::WrittenBook {
                title: "Chronicle".into(),
                filtered_title: false,
                author: "Alex".into(),
                generation: 1,
                pages: vec![],
                resolved: true
            }
        )]
    );
    assert!(read_stack(&mut reader).unwrap().is_empty());
    reader.finish().unwrap();
}

/// Extended 26.3 stack component codecs (`enchantments`, `stored_enchantments`,
/// `writable_book_content`, `fireworks`, `banner_patterns`, `trim`, `container`,
/// `bundle_contents`, `custom_data`) round-trip without trailing bytes.
#[test]
fn harness_reads_extended_stack_component_codecs() {
    use crate::vanilla_likeness::harness::codec::{Rd, Wr};
    use crate::vanilla_likeness::harness::packets::{Component, FireworkExplosionData, read_stack};

    let enc = vanilla::component_id("enchantments");
    let wb = vanilla::component_id("writable_book_content");
    let fw = vanilla::component_id("fireworks");
    let bp = vanilla::component_id("banner_patterns");
    let tr = vanilla::component_id("trim");
    let bnd = vanilla::component_id("bundle_contents");
    let ctr = vanilla::component_id("container");

    let mut wire = Wr::default();
    wire.varint(1)
        .varint(vanilla::item_id("diamond_chestplate"))
        .varint(7)
        .varint(0);
    // 1. enchantments: {id=3 -> lvl=4}
    wire.varint(enc).varint(1).varint(3).varint(4);
    // 2. writable_book_content: 1 page ("p1", no filtered)
    wire.varint(wb).varint(1).string("p1").bool(false);
    // 3. fireworks: duration=2, 1 star (shape=1, colors=[0xff0000], fade=[], trail=true, twinkle=false)
    wire.varint(fw)
        .varint(2)
        .varint(1)
        .varint(1)
        .varint(1)
        .i32(0xff0000)
        .varint(0)
        .bool(true)
        .bool(false);
    // 4. banner_patterns: 1 inline layer (stripe_top, dye 14)
    wire.varint(bp)
        .varint(1)
        .varint(0)
        .string("minecraft:stripe_top")
        .string("block.minecraft.banner.stripe_top")
        .varint(14);
    // 5. trim: holder ids 1 (#0) and 2 (#1)
    wire.varint(tr).varint(1).varint(2);
    // 6. bundle_contents: 1 ItemStackTemplate (stone x3, empty patch)
    wire.varint(bnd)
        .varint(1)
        .varint(vanilla::item_id("stone"))
        .varint(3)
        .varint(0)
        .varint(0);
    // 7. container: [None, Some(dirt x2)]
    wire.varint(ctr)
        .varint(2)
        .bool(false)
        .bool(true)
        .varint(vanilla::item_id("dirt"))
        .varint(2)
        .varint(0)
        .varint(0);
    // Sentinel trailing empty stack
    wire.varint(0);

    let mut r = Rd::new(&wire.0);
    let s = read_stack(&mut r).unwrap();
    assert_eq!(s.name(), "diamond_chestplate");
    assert_eq!(s.components.len(), 7);
    assert_eq!(
        s.components[0],
        (enc, Component::Enchantments(vec![(3, 4)]))
    );
    assert_eq!(
        s.components[1],
        (wb, Component::WritableBook(vec!["p1".into()]))
    );
    assert_eq!(
        s.components[2],
        (
            fw,
            Component::Fireworks {
                flight_duration: 2,
                explosions: vec![FireworkExplosionData {
                    shape: 1,
                    colors: vec![0xff0000],
                    fade_colors: vec![],
                    has_trail: true,
                    has_twinkle: false,
                }]
            }
        )
    );
    assert_eq!(
        s.components[3],
        (
            bp,
            Component::BannerPatterns(vec![("minecraft:stripe_top".into(), 14)])
        )
    );
    assert_eq!(
        s.components[4],
        (
            tr,
            Component::Trim {
                material: "#0".into(),
                pattern: "#1".into()
            }
        )
    );
    match &s.components[5] {
        (id, Component::Bundle(items)) => {
            assert_eq!(*id, bnd);
            assert_eq!(items.len(), 1);
            assert_eq!((items[0].name(), items[0].count), ("stone", 3));
        }
        other => panic!("unexpected bundle component: {other:?}"),
    }
    match &s.components[6] {
        (id, Component::Container(slots)) => {
            assert_eq!(*id, ctr);
            assert_eq!(slots.len(), 2);
            assert!(slots[0].is_none());
            let st = slots[1].as_ref().unwrap();
            assert_eq!((st.name(), st.count), ("dirt", 2));
        }
        other => panic!("unexpected container component: {other:?}"),
    }
    assert!(read_stack(&mut r).unwrap().is_empty());
    r.finish().unwrap();
}

/// Independent harness validation: `Server::tick(1)` advances `Server::now()`
/// by exact +1 virtual tick with zero wall-clock drift, event `seq` numbers are
/// strictly sequential, and event `tick` stamps are monotonically non-decreasing.
#[tokio::test(start_paused = true)]
async fn harness_virtual_clock_and_event_stamps_are_exact_and_monotonic() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("ClockCheck").await;
    let t0 = s.now();
    for step in 1..=25u64 {
        s.tick(1).await;
        assert_eq!(
            s.now(),
            t0 + step,
            "Server::now() must advance by exact +1 per tick(1)"
        );
    }
    let ev = a.events_since(0);
    assert!(!ev.is_empty(), "join + 25 ticks must record events");
    for (i, w) in ev.windows(2).enumerate() {
        assert_eq!(
            w[1].seq,
            w[0].seq + 1,
            "event seq must be contiguous at index {i}"
        );
        assert!(
            w[1].tick >= w[0].tick,
            "event tick must be monotonic at seq {}: {} -> {}",
            w[1].seq,
            w[0].tick,
            w[1].tick
        );
    }
    a.assert_healthy();
}

/// Independent harness validation: a burst of serverbound packets with distinct
/// sequence numbers preserves exact FIFO ordering in clientbound `BlockChangedAck`.
#[tokio::test(start_paused = true)]
async fn harness_packet_ordering_preserved_across_bursts() {
    use crate::vanilla_likeness::harness::packets::out;
    let s = Server::start(Spec::survival()).await;
    let a = s.join("OrderCheck").await;
    a.move_to([0.5, 64.0, 0.5], true);
    s.tick(1).await;
    let mark = a.mark();
    let burst: Vec<Vec<u8>> = (101..=108)
        .map(|seq| out::player_action(out::ABORT_DESTROY_BLOCK, [2, 64, 0], 1, seq))
        .collect();
    a.send_all(burst);
    s.settle().await;
    s.tick(2).await;
    let acks: Vec<i32> = a
        .events_since(mark)
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::BlockChangedAck { sequence } => Some(sequence),
            _ => None,
        })
        .collect();
    assert_eq!(
        acks,
        (101..=108).collect::<Vec<i32>>(),
        "BlockChangedAck must preserve strict FIFO order"
    );
    a.assert_healthy();
}

/// Independent harness validation: fixture mutations (blocks, inventory, time)
/// in one `Server` instance never leak into a subsequent fresh `Server`.
#[tokio::test(start_paused = true)]
async fn harness_fixtures_are_isolated_across_servers() {
    {
        let s1 = Server::start(Spec::survival()).await;
        s1.service.enable_control().expect("enable_control");
        let a1 = s1.join("First").await;
        s1.fixture_block([2, 64, 0], "stone", &[]).await;
        s1.fixture_inventory(&a1, &[(36, "diamond_sword", 1)]).await;
        s1.fixture_time(15_000, false).await;
        s1.tick(2).await;
        assert_eq!(
            a1.st().block([2, 64, 0]),
            Some(vanilla::default_state("stone"))
        );
        assert_eq!(a1.st().inventory[36].name(), "diamond_sword");
    }
    let s2 = Server::start(Spec::survival()).await;
    let a2 = s2.join("Second").await;
    assert_eq!(
        a2.st().block([2, 64, 0]),
        Some(vanilla::default_state("air")),
        "block edit leaked across servers"
    );
    assert_ne!(
        a2.st().inventory[36].name(),
        "diamond_sword",
        "inventory fixture leaked across servers"
    );
    a2.assert_healthy();
}

/// Independent harness validation: `tick_no_light_wait` advances exact virtual
/// ticks without hanging and delivers standard non-lighting packets.
#[tokio::test(start_paused = true)]
async fn harness_tick_no_light_wait_advances_exact_virtual_ticks() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("RawTick").await;
    let t0 = s.now();
    s.tick_no_light_wait(5).await;
    assert_eq!(
        s.now(),
        t0 + 5,
        "tick_no_light_wait(5) must advance virtual clock by exact 5 ticks"
    );
    a.assert_healthy();
}

/// Decoder self-check for the combat item components added on 2026-12-07.
/// Byte layouts follow `Weapon.STREAM_CODEC` (`world/item/component/Weapon.java:16`),
/// `BlocksAttacks.STREAM_CODEC` (`BlocksAttacks.java:35,103,116`),
/// `DamageResistant.STREAM_CODEC` (`DamageResistant.java:19`) and
/// `DeathProtection.STREAM_CODEC` (`DeathProtection.java:23`, ConsumeEffect
/// dispatch in registration order `ConsumeEffect.java:26-30`). Holder sets use
/// `ByteBufCodecs.holderSet` (count+1, 0 = tag) and sounds `ByteBufCodecs.holder`
/// (id+1, 0 = inline).
#[test]
fn harness_reads_combat_item_components() {
    use crate::vanilla_likeness::harness::codec::{Rd, Wr};
    use crate::vanilla_likeness::harness::packets::{
        BlocksAttacksData, Component, ConsumeEffectData, DamageReductionData, HolderSetRef,
        SoundRef, read_stack,
    };
    let weapon = vanilla::component_id("weapon");
    let blocks = vanilla::component_id("blocks_attacks");
    let resist = vanilla::component_id("damage_resistant");
    let death = vanilla::component_id("death_protection");
    let mut wire = Wr::default();
    wire.varint(1)
        .varint(vanilla::item_id("shield"))
        .varint(4)
        .varint(0);
    wire.varint(weapon).varint(3).f32(5.0);
    wire.varint(blocks).f32(0.25).f32(1.0);
    // one reduction: angle 90, no type set, base 0, factor 1; then a direct-set row (ids 7, 9)
    wire.varint(2);
    wire.f32(90.0).bool(false).f32(0.0).f32(1.0);
    wire.f32(45.0)
        .bool(true)
        .varint(3)
        .varint(7)
        .varint(9)
        .f32(1.0)
        .f32(0.5);
    wire.f32(3.0).f32(1.0).f32(1.0);
    wire.bool(true)
        .varint(0)
        .string("minecraft:bypasses_shield");
    wire.bool(true).varint(11);
    wire.bool(true)
        .varint(0)
        .string("minecraft:custom.break")
        .bool(true)
        .f32(16.0);
    wire.varint(resist).varint(0).string("minecraft:is_fire");
    // apply_effects [regeneration-like id 9, amp 1, 900 ticks], prob 1; clear_all; play_sound id 5
    wire.varint(death).varint(3);
    wire.varint(0)
        .varint(1)
        .varint(9)
        .varint(1)
        .varint(900)
        .bool(false)
        .bool(true)
        .bool(true)
        .bool(false)
        .f32(1.0);
    wire.varint(2);
    wire.varint(4).varint(6);
    let mut r = Rd::new(&wire.0);
    let s = read_stack(&mut r).unwrap();
    r.finish().unwrap();
    assert_eq!(
        s.components[0],
        (
            weapon,
            Component::Weapon {
                damage_per_attack: 3,
                disable_blocking_seconds: 5.0
            }
        )
    );
    assert_eq!(
        s.components[1],
        (
            blocks,
            Component::BlocksAttacks(BlocksAttacksData {
                block_delay_seconds: 0.25,
                disable_cooldown_scale: 1.0,
                damage_reductions: vec![
                    DamageReductionData {
                        horizontal_blocking_angle: 90.0,
                        types: None,
                        base: 0.0,
                        factor: 1.0
                    },
                    DamageReductionData {
                        horizontal_blocking_angle: 45.0,
                        types: Some(HolderSetRef::Direct(vec![7, 9])),
                        base: 1.0,
                        factor: 0.5,
                    },
                ],
                item_damage: (3.0, 1.0, 1.0),
                bypassed_by: Some(HolderSetRef::Tag("minecraft:bypasses_shield".into())),
                block_sound: Some(SoundRef::Registry(10)),
                disable_sound: Some(SoundRef::Inline {
                    location: "minecraft:custom.break".into(),
                    fixed_range: Some(16.0)
                }),
            })
        )
    );
    assert_eq!(
        s.components[2],
        (
            resist,
            Component::DamageResistant(HolderSetRef::Tag("minecraft:is_fire".into()))
        )
    );
    assert_eq!(
        s.components[3],
        (
            death,
            Component::DeathProtection(vec![
                ConsumeEffectData::ApplyEffects {
                    effects: vec![(9, 1, 900)],
                    probability: 1.0
                },
                ConsumeEffectData::ClearAllEffects,
                ConsumeEffectData::PlaySound(SoundRef::Registry(5)),
            ])
        )
    );
}

/// Play Login (`ClientboundLoginPacket` + `CommonPlayerSpawnInfo.STREAM_CODEC`)
/// placing the client in the level `dimension` of dimension type index `dim_type`.
fn spawn_login(dim_type: i32, dimension: &str) -> Vec<u8> {
    use crate::vanilla_likeness::harness::codec::Wr;
    let mut w = Wr::packet(vanilla::play_cb::LOGIN);
    w.i32(7)
        .bool(false)
        .varint(1)
        .string(dimension)
        .varint(20)
        .varint(8)
        .varint(8)
        .bool(false)
        .bool(true)
        .bool(false);
    w.varint(dim_type)
        .string(dimension)
        .i64(0)
        .varint(0)
        .varint(0)
        .bool(false)
        .bool(false)
        .bool(false)
        .varint(0)
        .varint(63);
    w.bool(false).bool(false);
    w.0
}

/// `ClientboundRespawnPacket`: `CommonPlayerSpawnInfo`, then the keep-data byte.
fn spawn_respawn(dim_type: i32, dimension: &str) -> Vec<u8> {
    use crate::vanilla_likeness::harness::codec::Wr;
    let mut w = Wr::packet(vanilla::play_cb::RESPAWN);
    w.varint(dim_type)
        .string(dimension)
        .i64(0)
        .varint(0)
        .varint(0)
        .bool(false)
        .bool(false)
        .bool(false)
        .varint(0)
        .varint(63);
    w.u8(0);
    w.0
}

/// `ClientboundLevelChunkWithLightPacket` with `sections` single-value
/// sections; section `i` holds block state `first + i` (biomes single value).
fn sectioned_chunk(x: i32, z: i32, sections: usize, first: i32) -> Vec<u8> {
    use crate::vanilla_likeness::harness::codec::Wr;
    let mut data = Wr::default();
    for i in 0..sections {
        // LevelChunkSection.write: nonEmptyBlockCount, fluidCount, states, biomes;
        // PalettedContainer single-value: bits 0, VarInt value, no data longs.
        data.i16(4096)
            .i16(0)
            .u8(0)
            .varint(first + i as i32)
            .u8(0)
            .varint(0);
    }
    let mut w = Wr::packet(vanilla::play_cb::LEVEL_CHUNK_WITH_LIGHT);
    w.i32(x)
        .i32(z)
        .varint(0)
        .varint(data.0.len() as i32)
        .raw(&data.0);
    // Block entities, then ClientboundLightUpdatePacketData (empty masks and arrays).
    w.varint(0)
        .varint(0)
        .varint(0)
        .varint(0)
        .varint(0)
        .varint(0)
        .varint(0);
    w.0
}

/// Dimension-aware chunk decoding: the section count of
/// `ClientboundLevelChunkWithLightPacket` is the level's
/// `LevelHeightAccessor.getSectionsCount` (`unz/data/minecraft/dimension_type`:
/// overworld min_y -64 height 384 → 24, the_nether / the_end min_y 0 height
/// 256 → 16). The type is the Login / Respawn `Holder<DimensionType>` index
/// into the synchronised `dimension_type` registry; entries from a known pack
/// carry no data (vanilla built-in values apply), entries with data use their
/// own `min_y` / `height`.
#[test]
fn harness_decodes_chunks_with_the_current_dimension_layout() {
    use crate::vanilla_likeness::harness::codec::{Nbt, Rd};
    use crate::vanilla_likeness::harness::packets::{ChunkLayout, decode};
    use crate::vanilla_likeness::harness::{ClientState, receive};

    let mut st = ClientState::default();
    let tall = Nbt::Compound(vec![
        ("min_y".into(), Nbt::Int(-128)),
        ("height".into(), Nbt::Int(512)),
    ]);
    st.record_registry(
        "minecraft:dimension_type".into(),
        vec![
            ("minecraft:the_nether".into(), None),
            ("minecraft:overworld".into(), None),
            ("minecraft:the_end".into(), None),
            ("test:tall".into(), Some(tall)),
            ("test:unknown".into(), None),
        ],
    );
    assert_eq!(st.layout, ChunkLayout::OVERWORLD, "layout before Login");
    assert_eq!(
        (
            ChunkLayout::OVERWORLD.sections(),
            ChunkLayout::THE_NETHER.sections(),
            ChunkLayout::THE_END.sections()
        ),
        (24, 16, 16)
    );

    // Nether: 16 sections decode; the old fixed overworld count cannot.
    let nether_chunk = sectioned_chunk(2, -3, 16, 1);
    assert!(
        decode(
            vanilla::play_cb::LEVEL_CHUNK_WITH_LIGHT,
            &mut Rd::new(&nether_chunk[1..])
        )
        .is_err(),
        "overworld layout must reject a 16-section chunk"
    );
    receive(&mut st, &spawn_login(0, "minecraft:the_nether"), 0);
    assert_eq!(
        (st.layout, st.dimension.as_deref()),
        (ChunkLayout::THE_NETHER, Some("minecraft:the_nether"))
    );
    receive(&mut st, &nether_chunk, 1);
    assert!(st.decode_errors.is_empty(), "{:?}", st.decode_errors);
    assert_eq!(st.chunks[&(2, -3)].len(), 16);
    assert_eq!(st.block([32, 0, -48]), Some(1), "y 0 is section 0");
    assert_eq!(st.block([47, 255, -33]), Some(16), "y 255 is section 15");
    assert_eq!(
        (st.block([32, -1, -48]), st.block([32, 256, -48])),
        (None, None),
        "outside the nether's build height"
    );

    // Respawn into the overworld: new level, old chunks dropped, 24 sections.
    receive(&mut st, &spawn_respawn(1, "minecraft:overworld"), 2);
    assert_eq!((st.layout, st.chunks.len()), (ChunkLayout::OVERWORLD, 0));
    receive(&mut st, &sectioned_chunk(0, 0, 24, 100), 3);
    assert!(st.decode_errors.is_empty(), "{:?}", st.decode_errors);
    assert_eq!(
        (
            st.block([0, -64, 0]),
            st.block([0, 319, 0]),
            st.block([0, 320, 0])
        ),
        (Some(100), Some(123), None)
    );

    // Same-level respawn keeps the client's chunks.
    receive(&mut st, &spawn_respawn(1, "minecraft:overworld"), 4);
    assert_eq!(st.chunks.len(), 1);

    // End: vanilla built-in values.
    receive(&mut st, &spawn_respawn(2, "minecraft:the_end"), 5);
    receive(&mut st, &sectioned_chunk(0, 0, 16, 1), 6);
    assert!(st.decode_errors.is_empty(), "{:?}", st.decode_errors);
    assert_eq!(st.layout, ChunkLayout::THE_END);

    // Synchronised data wins: min_y -128, height 512 → 32 sections.
    receive(&mut st, &spawn_respawn(3, "test:tall_level"), 7);
    assert_eq!(
        st.layout,
        ChunkLayout {
            min_y: -128,
            height: 512
        }
    );
    receive(&mut st, &sectioned_chunk(1, 1, 32, 1), 8);
    assert!(st.decode_errors.is_empty(), "{:?}", st.decode_errors);
    assert_eq!(
        (st.block([16, -128, 16]), st.block([16, 383, 16])),
        (Some(1), Some(32))
    );

    // A type with neither data nor a vanilla definition is reported.
    receive(&mut st, &spawn_respawn(4, "test:unknown_level"), 9);
    assert_eq!(st.decode_errors.len(), 1, "{:?}", st.decode_errors);
    assert!(
        st.decode_errors[0].contains("test:unknown"),
        "{:?}",
        st.decode_errors
    );
}

/// The SmolMC join path resolves the Login dimension type to the overworld
/// layout with no decode errors. (The level key is SmolMC's own; this is a
/// harness check, not a parity assertion.)
#[tokio::test(start_paused = true)]
async fn harness_join_tracks_overworld_dimension() {
    use crate::vanilla_likeness::harness::packets::ChunkLayout;
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Alice").await;
    {
        let st = a.st();
        assert!(st.dimension.is_some(), "Login level key recorded");
        assert_eq!(st.layout, ChunkLayout::OVERWORLD);
        assert!(st.chunks.values().all(|c| c.len() == 24));
    }
    a.assert_healthy();
}

/// `core/particles/VibrationParticleOption.java` `STREAM_CODEC`:
/// `PositionSource.STREAM_CODEC` (`world/level/gameevent/PositionSource.java`:
/// VarInt `POSITION_SOURCE_TYPE` id, `PositionSourceType` registers `block`
/// then `entity`), then VarInt `arrivalInTicks`. `BlockPositionSource`:
/// `BlockPos` long; `EntityPositionSource`: VarInt id, FLOAT yOffset.
/// Decoded inside `ClientboundLevelParticlesPacket` so the fields after the
/// options must line up.
#[test]
fn harness_reads_vibration_particle_options() {
    use crate::vanilla_likeness::harness::codec::{Rd, Wr};
    use crate::vanilla_likeness::harness::packets::{PositionSource, Vibration, decode};

    let level_particles = |source: &dyn Fn(&mut Wr), arrival: i32| {
        let mut w = Wr::default();
        w.varint(vanilla::particle("vibration"));
        source(&mut w);
        w.varint(arrival);
        w.bool(false).bool(true).f64(1.5).f64(64.0).f64(-2.5);
        w.f32(0.0)
            .f32(0.0)
            .f32(0.0)
            .f32(0.0)
            .f32(0.0)
            .f32(0.0)
            .varint(1)
            .varint(0);
        w.0
    };
    let cases: [(&dyn Fn(&mut Wr), i32, Vibration); 2] = [
        (
            &|w: &mut Wr| {
                w.varint(0).block_pos([5, -60, -7]);
            },
            3,
            Vibration {
                destination: PositionSource::Block([5, -60, -7]),
                arrival_ticks: 3,
            },
        ),
        (
            &|w: &mut Wr| {
                w.varint(1).varint(42).f32(1.62);
            },
            17,
            Vibration {
                destination: PositionSource::Entity {
                    id: 42,
                    y_offset: 1.62,
                },
                arrival_ticks: 17,
            },
        ),
    ];
    for (source, arrival, want) in cases {
        let wire = level_particles(source, arrival);
        let mut r = Rd::new(&wire);
        let Cb::Particles {
            particle,
            always,
            pos,
            count,
            ..
        } = decode(vanilla::play_cb::LEVEL_PARTICLES, &mut r).unwrap()
        else {
            panic!("not a particles packet")
        };
        r.finish().unwrap();
        assert_eq!(particle.name(), "vibration");
        assert_eq!(particle.vibration(), Some(want));
        assert_eq!(
            (always, pos, count),
            (true, [1.5, 64.0, -2.5], 1),
            "fields after the options misaligned"
        );
    }
    // An unregistered position source type is a decode error, not a guess.
    let wire = level_particles(
        &|w: &mut Wr| {
            w.varint(2).varint(0);
        },
        1,
    );
    assert!(decode(vanilla::play_cb::LEVEL_PARTICLES, &mut Rd::new(&wire)).is_err());
}

/// Stock witnesses for the shared-harness capabilities World slices asked for
/// (operator levels, same-world restart, join without PlayerLoaded,
/// view/simulation distance changes). Each one demonstrates its capability
/// against unmodified vanilla 26.3; expectations come from `unz/`.
mod stock_capabilities {
    use crate::vanilla_likeness::harness::packets::{Cb, out};
    use crate::vanilla_likeness::harness::stock::{Stock, StockOptions};
    use crate::vanilla_likeness::harness::{AutoReply, Client, Event, fmt_events};
    use crate::vanilla_likeness::vanilla;
    use std::time::Duration;

    const CONSOLE: Duration = Duration::from_secs(20);

    /// Own `ClientboundEntityEventPacket` permission events (24..=28,
    /// `world/entity/EntityEvent.java` PERMISSION_LEVEL_ALL..OWNERS), each
    /// with whether a Commands packet follows it.
    fn permission_events(events: &[Event], entity: i32) -> Vec<(i8, bool)> {
        events
            .iter()
            .enumerate()
            .filter_map(|(i, e)| match e.pkt {
                Cb::EntityEvent { id, event } if id == entity && (24..=28).contains(&event) => {
                    Some((
                        event,
                        events[i + 1..]
                            .iter()
                            .any(|f| f.id == vanilla::play_cb::COMMANDS),
                    ))
                }
                _ => None,
            })
            .collect()
    }

    /// Runs a console command and returns the first line after it that
    /// contains one of `outcomes` (so a wrong outcome fails with what
    /// arrived instead of a timeout).
    async fn console_outcome(stock: &Stock, cmd: &str, outcomes: &[&str]) -> String {
        let m = stock.mark();
        stock.command(cmd);
        stock
            .wait_line(m, |l| outcomes.iter().any(|o| l.contains(o)), CONSOLE, cmd)
            .await
    }

    async fn until_stock(stock: &Stock, c: &Client, what: &str, pred: impl Fn(&Client) -> bool) {
        for _ in 0..60 {
            if pred(c) {
                return;
            }
            stock.step_bulk(5).await;
        }
        panic!(
            "stock: `{what}` not reached within 300 ticks; last events:\n{}",
            fmt_events(
                &c.st()
                    .events
                    .iter()
                    .rev()
                    .take(25)
                    .cloned()
                    .collect::<Vec<_>>()
            )
        );
    }

    /// VANILLA: server/players/ServerOpListEntry.java (JsonObject constructor):
    ///   `level` → `PermissionLevel.byId` → `LevelBasedPermissionSet.forLevel`;
    ///   ops are keyed by uuid (`ServerOpList.getKeyForUser`), offline uuid =
    ///   `UUIDUtil.createOfflinePlayerUUID`. `PlayerList.placeNewPlayer` →
    ///   `sendPlayerPermissionLevel` (616-645) sends EntityEvent 24 + level
    ///   (ALL 24, MODERATORS 25, GAMEMASTERS 26, ADMINS 27, OWNERS 28), then
    ///   `Commands.sendCommands`. `PlayerList.op(nameAndId)` (591-602) uses
    ///   `operatorUserPermissions()` = `op-permission-level`
    ///   (`DedicatedServerProperties.java:146`, `deserializePermission`).
    /// EXPECT: ops.json players join with EntityEvent 24..28 for levels 0..4,
    ///   each followed by Commands; a non-op joins with 24; console `op`
    ///   with `op-permission-level=2` sends 26 then Commands.
    /// DETECTS: ops.json level ignored, wrong offline uuid (player not
    ///   recognised as op), op-permission-level not applied.
    #[tokio::test]
    #[ignore = "requires stock vanilla 26.3"]
    async fn stock_ops_json_levels_and_op_permission_level() {
        let names = ["VlLevel0", "VlLevel1", "VlLevel2", "VlLevel3", "VlLevel4"];
        let mut options = StockOptions::default().op_permission_level(2);
        for (level, name) in names.iter().enumerate() {
            options = options.op(name, level as u8);
        }
        let stock = Stock::start_with("smolmc-flat", options).await;
        stock.freeze().await;
        for (level, name) in names.iter().enumerate() {
            let c = stock.join(name).await;
            let got = permission_events(&c.events_since(0), c.entity());
            assert_eq!(
                got.first(),
                Some(&(24 + level as i8, true)),
                "{name}: ops.json level {level} must arrive as EntityEvent {} followed by Commands; got {got:?}",
                24 + level
            );
            c.assert_healthy();
        }
        let plain = stock.join("VlNotOp").await;
        let got = permission_events(&plain.events_since(0), plain.entity());
        assert_eq!(got.first(), Some(&(24, true)), "non-op join: {got:?}");
        let m = plain.mark();
        stock.op("VlNotOp").await;
        stock.quiet().await;
        let got = permission_events(&plain.events_since(m), plain.entity());
        assert_eq!(
            got,
            vec![(26, true)],
            "console op with op-permission-level=2 must send EntityEvent 26 then Commands"
        );
        plain.assert_healthy();
    }

    /// VANILLA: MinecraftServer.stopServer (674-700) saves players, levels
    ///   and level data on `stop`; Main loads the existing world on the next
    ///   start (`LevelStorageAccess.hasWorldData`). `setworldspawn` stores
    ///   the respawn data in level data; `gamerule respawn_radius 0` is a
    ///   level game rule; `PlayerSpawnFinder.findSpawn` with radius 0 has a
    ///   single candidate, `Vec3.atBottomCenterOf` of the spawn. View
    ///   distance comes from `view-distance` in the new server.properties
    ///   (Play Login `chunkRadius`).
    /// EXPECT: after `Stock::restart_with` on the same directory: game time
    ///   not earlier than before the stop, the gold block placed before the
    ///   stop, a NEW player spawning at exactly (5.5, 64, 5.5) (world spawn
    ///   set to 5 64 5 and radius 0 both persisted, and the restart did not
    ///   re-run the first-start `setworldspawn 0 64 0`), Login view 7.
    /// DETECTS: restart on a fresh world, set-up commands re-applied on
    ///   restart, world not saved before relaunch, new properties ignored.
    #[tokio::test]
    #[ignore = "requires stock vanilla 26.3"]
    async fn stock_restart_reuses_the_same_world() {
        let mut stock = Stock::start("smolmc-flat").await;
        stock.freeze().await;
        let first = stock.join("VlRestartA").await;
        stock.step_bulk(5).await;
        stock.setblock([3, 64, 3], "minecraft:gold_block").await;
        stock
            .run(
                "setworldspawn 5 64 5",
                "Set the world spawn point to 5, 64, 5",
            )
            .await;
        let before = stock.game_time().await;
        let work = stock.work_dir().to_path_buf();
        drop(first);
        stock
            .restart_with(StockOptions::default().view_distance(7))
            .await;
        assert_eq!(
            stock.work_dir(),
            work.as_path(),
            "restart changed the work dir"
        );
        let after = stock.freeze().await;
        assert!(
            after >= before,
            "game time went back across the restart: {before} -> {after}"
        );
        let c = stock.join("VlRestartB").await;
        until_stock(&stock, &c, "spawn position and chunk (0, 0)", |c| {
            let st = c.st();
            st.position.is_some() && st.block([3, 64, 3]).is_some()
        })
        .await;
        let st = c.st();
        assert_eq!(
            st.block([3, 64, 3]),
            Some(vanilla::default_state("gold_block")),
            "block placed before the restart"
        );
        assert_eq!(
            st.position,
            Some([5.5, 64.0, 5.5]),
            "new player spawn after the restart"
        );
        let view = st.events.iter().find_map(|e| match e.pkt {
            Cb::Login { view, .. } => Some(view),
            _ => None,
        });
        assert_eq!(view, Some(7), "view-distance from the restart's properties");
        drop(st);
        c.assert_healthy();
    }

    /// VANILLA: server/network/ServerGamePacketListenerImpl.java
    ///   `hasClientLoaded` (2544) is false until `handleAcceptPlayerLoad`
    ///   (578) or until `clientLoadedTimeoutTimer` (60,
    ///   `CLIENT_LOADED_TIMEOUT_TIME`) has counted down in `ServerPlayer.tick`;
    ///   `ServerPlayer.isInvulnerableTo` (1465) is true while it is false, so
    ///   `DamageCommand` fails with `commands.damage.invulnerable` ("Target
    ///   is invulnerable to the given damage type").
    /// EXPECT: a player joined with `player_loaded: false` cannot be damaged;
    ///   after it sends `ServerboundPlayerLoadedPacket` it can ("Applied 1");
    ///   a default join can be damaged at once.
    /// LIMITS: players tick in real time under `tick freeze`, so the first
    ///   check must complete well within 60 player ticks (3 s); a slower
    ///   host fails it as ENV.
    /// DETECTS: `Stock::join_with` sending PlayerLoaded anyway.
    #[tokio::test]
    #[ignore = "requires stock vanilla 26.3"]
    async fn stock_join_without_player_loaded_is_not_yet_loaded() {
        let stock = Stock::start("smolmc-flat").await;
        stock.freeze().await;
        let outcomes = [
            "Target is invulnerable to the given damage type",
            "Applied ",
        ];
        let started = std::time::Instant::now();
        let c = stock
            .join_with(
                "VlUnloaded",
                AutoReply {
                    player_loaded: false,
                    ..AutoReply::default()
                },
            )
            .await;
        let line =
            console_outcome(&stock, "damage VlUnloaded 1 minecraft:generic", &outcomes).await;
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_millis(2500),
            "ENV: unloaded check took {elapsed:?} (CLIENT_LOADED_TIMEOUT_TIME is 60 player ticks = 3 s)"
        );
        assert!(
            line.contains(outcomes[0]),
            "player without PlayerLoaded was damaged: {line}"
        );
        c.send(out::player_loaded());
        stock.quiet().await;
        stock.step(1).await;
        let line =
            console_outcome(&stock, "damage VlUnloaded 1 minecraft:generic", &outcomes).await;
        assert!(line.contains("Applied 1"), "after PlayerLoaded: {line}");

        let loaded = stock.join("VlLoaded").await;
        let line = console_outcome(&stock, "damage VlLoaded 1 minecraft:generic", &outcomes).await;
        assert!(line.contains("Applied 1"), "default join: {line}");
        c.assert_healthy();
        loaded.assert_healthy();
    }

    /// VANILLA: `view-distance` / `simulation-distance` properties
    ///   (`DedicatedServerProperties.java:153-154`) are advertised in the
    ///   Play Login packet. JSON-RPC `serversettings/view_distance/set` and
    ///   `serversettings/simulation_distance/set`
    ///   (`server/jsonrpc/IncomingRpcMethods.java:103,105`) →
    ///   `DedicatedServer.setViewDistance/setSimulationDistance` →
    ///   `PlayerList.setViewDistance` (888-899: broadcast
    ///   `ClientboundSetChunkCacheRadiusPacket(viewDistance)`, varint, then
    ///   `ChunkMap.setServerViewDistance` re-tracks every player, dropping
    ///   chunks outside the new view with `ClientboundForgetLevelChunkPacket`)
    ///   and `PlayerList.setSimulationDistance` (901-912:
    ///   `ClientboundSetSimulationDistancePacket`, varint).
    /// EXPECT: Login view 6 / simulation 5; after set view 3: exactly one
    ///   SetChunkCacheRadius(3) and ForgetChunk(5, 0) but no ForgetChunk(0, 0);
    ///   after set simulation 2: exactly one SetSimulationDistance(2).
    /// DETECTS: properties or RPC not reaching the server, management
    ///   transport broken.
    #[tokio::test]
    #[ignore = "requires stock vanilla 26.3"]
    async fn stock_view_and_simulation_distance_properties_and_rpc() {
        let stock = Stock::start_with(
            "smolmc-flat",
            StockOptions::default()
                .view_distance(6)
                .simulation_distance(5)
                .management_server(),
        )
        .await;
        stock.freeze().await;
        let c = stock.join("VlView").await;
        let login = c.st().events.iter().find_map(|e| match e.pkt {
            Cb::Login { view, sim, .. } => Some((view, sim)),
            _ => None,
        });
        assert_eq!(login, Some((6, 5)), "Login (view, simulation)");
        until_stock(&stock, &c, "chunk (5, 0) within view 6", |c| {
            c.st().chunks.contains_key(&(5, 0))
        })
        .await;

        let m = c.mark();
        stock.set_view_distance(3).await;
        let ev = c.events_since(m);
        let radius: Vec<_> = ev
            .iter()
            .filter(|e| e.id == vanilla::play_cb::SET_CHUNK_CACHE_RADIUS)
            .map(|e| e.raw.clone())
            .collect();
        assert_eq!(
            radius,
            vec![vec![3u8]],
            "SetChunkCacheRadius:\n{}",
            fmt_events(&ev)
        );
        let forgot = |x: i32, z: i32| {
            ev.iter()
                .any(|e| matches!(e.pkt, Cb::ForgetChunk { x: fx, z: fz } if (fx, fz) == (x, z)))
        };
        assert!(
            forgot(5, 0),
            "chunk (5, 0) not forgotten after view 3:\n{}",
            fmt_events(&ev)
        );
        assert!(!forgot(0, 0), "own chunk forgotten:\n{}", fmt_events(&ev));

        let m = c.mark();
        stock.set_simulation_distance(2).await;
        let ev = c.events_since(m);
        let sim: Vec<_> = ev
            .iter()
            .filter(|e| e.id == vanilla::play_cb::SET_SIMULATION_DISTANCE)
            .map(|e| e.raw.clone())
            .collect();
        assert_eq!(
            sim,
            vec![vec![2u8]],
            "SetSimulationDistance:\n{}",
            fmt_events(&ev)
        );
        c.assert_healthy();
    }
}
