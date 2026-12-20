//! Living entity tracking, AI, XP, and player-launched projectiles.

mod ai;
mod ai_deep;
mod attr_base_matrix;
mod attr_base_negatives;
mod attr_base_rows;
mod attr_base_support;
mod attr_ops_identity;
mod attr_ops_order;
mod attributes_matrix;
mod fishing;
mod fishing_deep;
mod generated_mobs;
mod lifecycle;
mod lifecycle_deep;
mod loot_xp_matrix;
mod mobs_deep;
mod pairing;
mod projectile_matrix;
mod projectiles;
mod projectiles_deep;
mod vehicles_villagers;
mod xp;

mod animal_food_matrix;

mod sheep_dye_matrix;

mod edge_drops_items;
mod edge_drops_life;
mod edge_drops_merge;
mod edge_drops_orbs;
mod edge_drops_support;
mod edge_drops_xpsrc;

mod edge_spawn_despawn;
mod edge_spawn_eggs;
mod edge_spawn_kill;
mod edge_spawn_natural;
mod edge_spawn_nbt;
mod edge_spawn_spawner;
mod edge_spawn_summon;
mod edge_spawn_support;

mod edge_natspawn_animals;
mod edge_natspawn_caps;
mod edge_natspawn_support;

mod edge_npc_trader_lifecycle;
mod edge_npc_trader_persist;
mod edge_npc_trader_support;
mod edge_npc_trader_trade;
mod edge_npc_trader_wire;

mod edge_npc_villager_trade_flow;
mod edge_npc_villager_trade_offers;
mod edge_npc_villager_trade_support;
mod edge_npc_villager_trade_wire;

mod edge_phys_blocks;
mod edge_phys_hazards;
mod edge_phys_motion;
mod edge_phys_support;

mod edge_sync2_cadence;
mod edge_sync2_rows;
mod edge_sync2_support;
mod edge_sync_add;
mod edge_sync_events;
mod edge_sync_meta;
mod edge_sync_support;
mod edge_sync_types;

mod edge_ai_ambient;
mod edge_ai_animals;
mod edge_ai_support;
mod edge_ai_swell;
mod edge_ai_targeting;

mod edge_sounds_cadence;
mod edge_sounds_matrix;
mod edge_sounds_support;
mod edge_sounds_variants;

mod edge_ride2_boats;
mod edge_ride2_carts;
mod edge_ride2_rails;
mod edge_ride2_support;
mod edge_ride_boats;
mod edge_ride_minecarts;
mod edge_ride_support;

mod edge_breed_breeding;
mod edge_breed_growth;
mod edge_breed_interact;
mod edge_breed_support;
mod edge_breed_tame;
mod edge_breed_transform;

mod edge_evt_catalog;
mod edge_evt_rows;
mod edge_evt_smolmc;
mod edge_evt_stock;
mod edge_evt_support;

mod edge_targets_creeper;
mod edge_targets_skeleton;
mod edge_targets_support;
mod edge_targets_wolf;
mod edge_targets_zombie;

mod ent_stock_witness;
mod ent_stock_witness2;
mod ent_stock_witness3;
mod ent_stock_witness_arrows;

mod edge_fish2_enchant;
mod edge_fish2_limit;
mod edge_fish2_loot;
mod edge_fish2_support;

mod edge_persist2_smolmc;
mod edge_persist2_stock;
mod edge_persist2_support;
mod edge_persist_smolmc;
mod edge_persist_stock;
mod edge_persist_support;

mod edge_conv_scenarios;
mod edge_conv_support;

mod edge_proj3_smolmc;
mod edge_proj3_stock;
mod edge_proj3_support;
mod edge_proj_smolmc;
mod edge_proj_stock;
mod edge_proj_support;

mod edge_ai_goals2_break;
mod edge_ai_goals2_gates;
mod edge_ai_goals2_support;

mod edge_tame2_horse;
mod edge_tame2_llama;
mod edge_tame2_support;

mod edge_loot2_matrix;
mod edge_loot2_rows;
mod edge_loot2_scenarios;
mod edge_loot2_support;

mod edge_breed2_breeding;
mod edge_breed2_cross;
mod edge_breed2_gates;
mod edge_breed2_support;

mod edge_raid_bossbar;
mod edge_raid_bottle;
mod edge_raid_omen;
mod edge_raid_persist;
mod edge_raid_support;
mod edge_raid_waves;

mod edge_patrol_captain;
mod edge_patrol_group;
mod edge_patrol_support;

mod edge_drops2_equipment;
mod edge_drops2_griefing;
mod edge_drops2_hazards;
mod edge_drops2_smelt;
mod edge_drops2_support;

mod edge_mobcombat_home;
mod edge_mobcombat_ignite;
mod edge_mobcombat_reinforce;
mod edge_mobcombat_support;

mod edge_bucket2;
mod edge_interact_support;
mod edge_leash_knots;
mod edge_leash_matrix;
mod edge_leash_physics;
mod edge_leash_support;
mod edge_shear2;

mod edge_tax_amphibian_axolotl;
mod edge_tax_amphibian_frog;
mod edge_tax_amphibian_support;
mod edge_tax_amphibian_tadpole;

mod edge_tax_aquatic_fish_puffer;
mod edge_tax_aquatic_nautilus;
mod edge_tax_aquatic_squid_dolphin;
mod edge_tax_aquatic_support;
mod edge_tax_aquatic_turtle;

mod edge_tax_bat_combat;
mod edge_tax_bat_probe;
mod edge_tax_bat_probe2;
mod edge_tax_bat_state;
mod edge_tax_bat_support;

mod edge_tax_boss_dragon_combat;
mod edge_tax_boss_dragon_crystals;
mod edge_tax_boss_dragon_support;

mod edge_tax_boss_wither_bar;
mod edge_tax_boss_wither_combat;
mod edge_tax_boss_wither_loot;
mod edge_tax_boss_wither_support;

mod edge_tax_cubes_combat;
mod edge_tax_cubes_loot_sound;
mod edge_tax_cubes_size_core;
mod edge_tax_cubes_support;

mod edge_tax_decor_cush;
mod edge_tax_decor_mann;

mod edge_tax_decoration_armorstand_equipment;
mod edge_tax_decoration_armorstand_flags;
mod edge_tax_decoration_armorstand_support;

mod edge_tax_equine_chested;
mod edge_tax_equine_horse;
mod edge_tax_equine_llama;
mod edge_tax_equine_support;

mod edge_tax_golem_copper;
mod edge_tax_golem_iron;
mod edge_tax_golem_snow;
mod edge_tax_golem_support;

mod edge_tax_happyghast;

mod edge_tax_illager_loot_core;
mod edge_tax_illagers_support;

mod edge_tax_land_allay_interact;
mod edge_tax_land_allay_support;

mod edge_tax_land_armadillo_brush;
mod edge_tax_land_armadillo_state;
mod edge_tax_land_armadillo_support;
mod edge_tax_land_panda_genes;
mod edge_tax_land_parrot_fall;
mod edge_tax_land_polarbear_combat;
mod edge_tax_land_polarbear_loot;
mod edge_tax_land_polarbear_support;

mod edge_tax_livestock_camel_sniffer;
mod edge_tax_livestock_goat_strider_pig;
mod edge_tax_livestock_mooshroom_sheep_chicken;
mod edge_tax_livestock_support;

mod edge_tax_monsters_blaze_core;
mod edge_tax_monsters_blaze_support;

mod edge_tax_monsters_breeze_core;
mod edge_tax_monsters_breeze_support;

mod edge_tax_monsters_evoker_core;

mod edge_tax_monsters_hoglin_core;
mod edge_tax_monsters_hoglin_support;

mod edge_tax_monsters_illusioner_core;

mod edge_tax_monsters_melee_creaking;
mod edge_tax_monsters_melee_support;
mod edge_tax_monsters_melee_warden;

mod edge_tax_monsters_piglin_core;
mod edge_tax_monsters_piglin_support;
mod edge_tax_monsters_pillager_core;

mod edge_tax_monsters_ranged_enderman_core;
mod edge_tax_monsters_ranged_enderman_support;

mod edge_tax_monsters_ranged_shulker_guardian_core;
mod edge_tax_monsters_ranged_shulker_guardian_support;

mod edge_tax_monsters_ravager_core;

mod edge_tax_monsters_vex_core;
mod edge_tax_monsters_vindicator_core;

mod edge_tax_monsters_witch_core;
mod edge_tax_monsters_witch_support;

mod edge_tax_omin;

mod edge_tax_phgh_combat;
mod edge_tax_phgh_probe;
mod edge_tax_phgh_state;
mod edge_tax_phgh_support;

mod edge_tax_projl_bottle;
mod edge_tax_projl_cloud;
mod edge_tax_projl_probe;
mod edge_tax_projl_spectral;
mod edge_tax_projl_support;
mod edge_tax_projl_trident;

mod edge_tax_remn_support;

mod edge_tax_small_animals_bee;
mod edge_tax_small_animals_cat;
mod edge_tax_small_animals_fox;
mod edge_tax_small_animals_rabbit;
mod edge_tax_small_animals_support;
