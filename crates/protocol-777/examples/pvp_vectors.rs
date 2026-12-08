//! Original codec vectors, consumable by an independently supplied reference
//! decoder. No reference source/assets/dependencies are built or distributed.
use smolmc_protocol_777::{
    play,
    pvp::{self, Item},
    recipes::{self, Category, Display},
    ui,
};
use std::io::{self, Write};
fn main() -> io::Result<()> {
    let mut slots = [Item::Empty; 46];
    slots[36] = Item::IronSword;
    slots[9] = Item::DiamondSword;
    let mut chest = [Item::Empty; 63];
    chest[0] = Item::new(Item::IronPickaxe.id(), 1, 7).unwrap();
    let mut crafting = [Item::Empty; 46];
    crafting[0] = Item::named("minecraft:oak_planks", 4).unwrap();
    crafting[1] = Item::named("minecraft:oak_log", 1).unwrap();
    let mut furnace = [Item::Empty; 39];
    furnace[0] = Item::named("minecraft:raw_iron", 2).unwrap();
    furnace[1] = Item::named("minecraft:charcoal", 1).unwrap();
    furnace[2] = Item::named("minecraft:iron_ingot", 1).unwrap();
    let recipe_displays = [
        Display {
            width: 1,
            height: 1,
            ingredients: &[&[163, 178]],
            output: 63,
            count: 4,
            category: Category::BuildingBlocks,
        },
        Display {
            width: 3,
            height: 3,
            ingredients: &[&[62], &[62], &[62], &[], &[1060], &[], &[], &[1060], &[]],
            output: 1037,
            count: 1,
            category: Category::Equipment,
        },
        Display {
            width: 3,
            height: 3,
            ingredients: &[
                &[9, 62, 1537],
                &[9, 62, 1537],
                &[9, 62, 1537],
                &[9, 62, 1537],
                &[],
                &[9, 62, 1537],
                &[9, 62, 1537],
                &[9, 62, 1537],
                &[9, 62, 1537],
            ],
            output: 407,
            count: 1,
            category: Category::Misc,
        },
        Display {
            width: 1,
            height: 2,
            ingredients: &[&[1010, 1011], &[1060]],
            output: 395,
            count: 4,
            category: Category::Misc,
        },
        Display {
            width: 3,
            height: 3,
            ingredients: &[&[63], &[63], &[63], &[63], &[], &[63], &[63], &[63], &[63]],
            output: 404,
            count: 1,
            category: Category::Misc,
        },
        Display {
            width: 2,
            height: 3,
            ingredients: &[&[1018], &[1018], &[1018], &[1060], &[], &[1060]],
            output: 1048,
            count: 1,
            category: Category::Equipment,
        },
        Display {
            width: 1,
            height: 3,
            ingredients: &[&[1018], &[1060], &[1060]],
            output: 1046,
            count: 1,
            category: Category::Equipment,
        },
        Display {
            width: 1,
            height: 3,
            ingredients: &[&[62], &[62], &[1060]],
            output: 1035,
            count: 1,
            category: Category::Equipment,
        },
        Display {
            width: 2,
            height: 3,
            ingredients: &[&[63], &[63], &[63], &[63], &[63], &[63]],
            output: 889,
            count: 3,
            category: Category::Redstone,
        },
        Display {
            width: 3,
            height: 3,
            ingredients: &[
                &[1012],
                &[1012],
                &[1012],
                &[],
                &[1060],
                &[],
                &[],
                &[1060],
                &[],
            ],
            output: 1052,
            count: 1,
            category: Category::Equipment,
        },
        Display {
            width: 3,
            height: 3,
            ingredients: &[
                &[1018],
                &[],
                &[1018],
                &[1018],
                &[1018],
                &[1018],
                &[1018],
                &[1018],
                &[1018],
            ],
            output: 1081,
            count: 1,
            category: Category::Equipment,
        },
    ];
    // Protocol 777's untrusted stack uses a length-prefixed damage component.
    let mut creative_slot = smolmc_protocol_777::login::Encoder::new(0x39);
    creative_slot.raw(&44_i16.to_be_bytes());
    creative_slot.varint(1);
    creative_slot.varint(pvp::Item::IronPickaxe.id());
    creative_slot.varint(1);
    creative_slot.varint(0);
    creative_slot.varint(smolmc_protocol_777::items::DAMAGE_COMPONENT);
    creative_slot.varint(1);
    creative_slot.varint(7);
    let creative_slot = creative_slot.finish();
    assert_eq!(
        pvp::decode(&creative_slot).unwrap(),
        Some(pvp::Action::CreativeSlot {
            slot: 44,
            item: pvp::Item::new(pvp::Item::IronPickaxe.id(), 1, 7),
        })
    );
    let packets = [
        ("ServerboundSetCreativeModeSlotPacket", creative_slot),
        (
            "ClientboundLevelParticlesPacket",
            pvp::particles(
                pvp::PARTICLE_SMOKE,
                [8., 64.9, 9.],
                [0.23, 0.35, 0.23],
                0.035,
                9,
            ),
        ),
        (
            "ClientboundCommandsPacket",
            play::commands(&["arena_status".into(), "isolate".into(), "together".into()]),
        ),
        (
            "ClientboundContainerSetContentPacket",
            pvp::inventory(0, &slots, Item::Empty),
        ),
        ("ClientboundOpenScreenPacket", pvp::open_chest(4)),
        (
            "ClientboundContainerSetContentPacket",
            pvp::menu_contents(4, 9, &chest, Item::DiamondSword),
        ),
        ("ClientboundContainerClosePacket", pvp::close_menu(4)),
        ("ClientboundOpenScreenPacket", pvp::open_crafting_table(5)),
        (
            "ClientboundContainerSetContentPacket",
            pvp::menu_contents(5, 1, &crafting, Item::Empty),
        ),
        ("ClientboundOpenScreenPacket", pvp::open_furnace(6)),
        (
            "ClientboundContainerSetContentPacket",
            pvp::menu_contents(6, 10, &furnace, Item::Empty),
        ),
        (
            "ClientboundContainerSetDataPacket",
            pvp::menu_property(6, 2, 30),
        ),
        (
            "ClientboundRecipeBookAddPacket",
            recipes::book(&recipe_displays),
        ),
        (
            "ClientboundPlaceGhostRecipePacket",
            recipes::ghost(5, &recipe_displays[1]),
        ),
        (
            "ClientboundUpdateRecipesPacket",
            recipes::furnace_inputs(&[62, 88, 91, 163, 1017, 1019, 1021]),
        ),
        ("ClientboundSetHealthPacket", pvp::health_full(14., 12, 3.5)),
        (
            "ClientboundSetEquipmentPacket",
            pvp::equipment(7, Item::IronSword, Item::Shield),
        ),
        (
            "ClientboundSetEquipmentPacket",
            pvp::equipment(118, Item::Bow, Item::Empty),
        ),
        ("ClientboundSwingAnimationPacket", pvp::swing(7, 0)),
        (
            "ClientboundSetEntityMotionPacket",
            pvp::velocity(7, [0.4, 0.4, -0.4]),
        ),
        ("ClientboundSetEntityDataPacket", pvp::metadata(7, 14.)),
        ("ClientboundSetEntityDataPacket", pvp::living_flags(7, 0x03)),
        (
            "ClientboundSetEntityDataPacket",
            pvp::mob_aggressive(118, true),
        ),
        ("ClientboundSetEntityDataPacket", pvp::tnt_fuse(99, 80)),
        (
            "ClientboundAddEntityPacket",
            pvp::spawn_entity(
                100,
                pvp::ENTITY_ARROW,
                [10.5, 65.5, 8.5],
                [0.4, 0.2, 0.0],
                16,
                64,
                7,
            ),
        ),
        (
            "ClientboundAddEntityPacket",
            pvp::spawn_entity(
                101,
                pvp::ENTITY_TNT,
                [10.5, 64.0, 8.5],
                [0.02, 0.2, -0.02],
                0,
                0,
                0,
            ),
        ),
        (
            "ClientboundAddEntityPacket",
            pvp::spawn_entity(
                102,
                pvp::ENTITY_FALLING_BLOCK,
                [10.5, 66.0, 8.5],
                [0.; 3],
                0,
                0,
                121,
            ),
        ),
        (
            "ClientboundCooldownPacket",
            pvp::cooldown("minecraft:shield", 100),
        ),
        (
            "ClientboundExplodePacket",
            pvp::explode([10.5, 64.5, 8.5], 4.0, 3, Some([0.5, 0.5, 0.0])),
        ),
        (
            "ClientboundExplodePacket",
            pvp::explode([10.5, 64.5, 8.5], 4.0, 3, None),
        ),
        ("ClientboundHurtAnimationPacket", pvp::hurt(7, 42.)),
        ("ClientboundEntityEventPacket", pvp::death(7)),
        ("ClientboundEntityEventPacket", pvp::finish_using_item(7)),
        ("ClientboundPlayerCombatKillPacket", pvp::killed(7)),
        ("ClientboundRespawnPacket", pvp::respawn(0, 2)),
        ("ClientboundDamageEventPacket", pvp::damage(7, 8, 0)),
    ];
    let additional = [
        (
            "ClientboundUpdateAttributesPacket",
            pvp::attributes(7, Item::IronSword),
        ),
        ("ClientboundAnimatePacket", pvp::critical(7)),
        (
            "ServerboundPlayerActionPacket",
            vec![0x29, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        ),
        ("ServerboundPlaceRecipePacket", vec![0x27, 5, 1, 1]),
    ];
    let effects = [
        (
            "ClientboundLevelEventPacket",
            play::mining_hit([8, 64, 11], 2, false),
        ),
        (
            "ClientboundLevelEventPacket",
            play::mining_hit([8, 64, 11], 2, true),
        ),
        (
            "ClientboundBlockUpdatePacket",
            play::block_correction([10, 64, 8], 6883),
        ),
        (
            "ClientboundBlockUpdatePacket",
            play::block_correction([10, 65, 8], 4926),
        ),
        (
            "ClientboundBlockUpdatePacket",
            play::block_correction([10, 65, 7], 4927),
        ),
        (
            "ClientboundBlockUpdatePacket",
            play::block_correction([10, 64, 9], 6889),
        ),
        (
            "ClientboundBlockUpdatePacket",
            play::block_correction([13, 64, 7], 7254),
        ),
        (
            "ClientboundBlockUpdatePacket",
            play::block_correction([13, 64, 7], 7252),
        ),
        (
            "ClientboundBlockUpdatePacket",
            play::block_correction([13, 64, 8], 24197),
        ),
        (
            "ClientboundBlockUpdatePacket",
            play::block_correction([13, 64, 9], 8795),
        ),
        (
            "ClientboundBlockUpdatePacket",
            play::block_correction([13, 64, 10], 2033),
        ),
        (
            "ClientboundBlockEventPacket",
            play::chest_lid([10, 64, 8], true),
        ),
        (
            "ClientboundBlockEventPacket",
            play::chest_lid([10, 64, 8], false),
        ),
        (
            "ClientboundSoundPacket",
            pvp::chest_sound(true, [10, 64, 8], 42),
        ),
        (
            "ClientboundSoundPacket",
            pvp::chest_sound(false, [10, 64, 8], 42),
        ),
        (
            "ClientboundSoundPacket",
            pvp::door_sound(true, [13, 64, 7], 42),
        ),
        (
            "ClientboundSoundPacket",
            pvp::sound("minecraft:entity.player.attack.sweep", [8., 64., 8.], 42),
        ),
        (
            "ClientboundSoundPacket",
            pvp::mob_sound(
                "minecraft:entity.creeper.primed",
                [8., 64., 8.],
                42,
                true,
                0.5,
            ),
        ),
        (
            "ClientboundLevelParticlesPacket",
            pvp::particles(77, [8., 64.9, 9.], [0., 0., 1.], 0., 0),
        ),
        (
            "ClientboundLevelParticlesPacket",
            pvp::particles(14, [8., 64.9, 9.], [0.1, 0., 0.1], 0.2, 3),
        ),
        (
            "ClientboundSetTimePacket",
            play::set_time_full(120, 0, 13000, 0.0, 1.0),
        ),
        (
            "ClientboundUpdateMobEffectPacket",
            ui::update_mob_effect(7, pvp::EFFECT_REGENERATION, 1, 100, 6),
        ),
        (
            "ClientboundRemoveMobEffectPacket",
            ui::remove_mob_effect(7, pvp::EFFECT_REGENERATION),
        ),
        (
            "ClientboundSetObjectivePacket",
            ui::set_objective("smol", 0, "SmolMC", 0),
        ),
        (
            "ClientboundSetDisplayObjectivePacket",
            ui::set_display_objective(1, "smol"),
        ),
        (
            "ClientboundSetScorePacket",
            ui::set_score("row1", "smol", 10, Some("Line 1")),
        ),
        (
            "ClientboundResetScorePacket",
            ui::reset_score("row1", Some("smol")),
        ),
        (
            "ClientboundSetTitleTextPacket",
            ui::set_title_text("Wave 1"),
        ),
        (
            "ClientboundSetSubtitleTextPacket",
            ui::set_subtitle_text("Fight"),
        ),
        (
            "ClientboundSetTitlesAnimationPacket",
            ui::set_titles_animation(5, 40, 10),
        ),
        ("ClientboundClearTitlesPacket", ui::clear_titles(true)),
        (
            "ClientboundSetActionBarTextPacket",
            ui::set_action_bar_text("Ready"),
        ),
        (
            "ClientboundBossEventPacket",
            ui::boss_event_add(&[0xaa; 16], "Boss", 0.75, 2, 0, 0),
        ),
        (
            "ClientboundBossEventPacket",
            ui::boss_event_progress(&[0xaa; 16], 0.5),
        ),
        (
            "ClientboundBossEventPacket",
            ui::boss_event_name(&[0xaa; 16], "Boss 2"),
        ),
        (
            "ClientboundBossEventPacket",
            ui::boss_event_remove(&[0xaa; 16]),
        ),
        (
            "ClientboundPlayerAbilitiesPacket",
            ui::player_abilities(0x0c, 0.05, 0.1),
        ),
        ("ClientboundGameEventPacket", ui::game_event(3, 1.0)),
        ("ClientboundOpenScreenPacket", pvp::open_double_chest(9)),
        (
            "ClientboundAddEntityPacket",
            pvp::spawn_entity(105, pvp::ENTITY_ZOMBIE, [8.5, 64.0, 8.5], [0.; 3], 0, 64, 0),
        ),
        (
            "ClientboundAddEntityPacket",
            pvp::spawn_entity(
                106,
                pvp::ENTITY_ENDER_PEARL,
                [8.5, 65.5, 8.5],
                [0.4, 0.3, 0.0],
                0,
                0,
                7,
            ),
        ),
        (
            "ClientboundSetEntityDataPacket",
            pvp::creeper_meta(107, 1, false, true),
        ),
        (
            "ClientboundSetEntityDataPacket",
            pvp::player_absorption(7, 4.0),
        ),
        (
            "ClientboundSetEntityDataPacket",
            pvp::entity_air_supply(7, 150),
        ),
        (
            "ClientboundSetEntityDataPacket",
            pvp::fishing_hook_meta(108, 8),
        ),
        (
            "ClientboundSetEntityDataPacket",
            pvp::throwable_item_meta(106, Item::Apple),
        ),
    ];
    let mut out = io::stdout().lock();
    for (name, packet) in packets.into_iter().chain(additional).chain(effects) {
        out.write_all(&(name.len() as u16).to_be_bytes())?;
        out.write_all(name.as_bytes())?;
        out.write_all(&(packet.len() as u32).to_be_bytes())?;
        out.write_all(&packet)?;
    }
    Ok(())
}
