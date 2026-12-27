//! Interactions and grazing for the passive animals already owned by the directory.
use super::{InstanceDir, Mob, MobKind, WorldCtx};
use crate::gameplay::{Delivery, InventoryPolicy, State};
use crate::worlds::lighting::Reply;
use smolmc_protocol_777::{
    presence::EntitySnapshot,
    pvp::{self, Item},
};
use smolmc_world::{Material, WorldError, collision::TerrainSnapshot};
use std::time::Duration;
use tokio::{sync::oneshot, time::Instant};

const FIRST_DYE: i32 = 1199;
const FIRST_WOOL: i32 = 250;

/// `unz/data/minecraft/tags/item/<species>_food.json`: the breeding-food
/// tag each ageable delegate accepts in `Animal.mobInteract`. Species
/// without an explicit `MobKind` variant (rabbit, turtle, frog, sniffer)
/// resolve through the generated `MobKind::Spec` registry.
fn breeding_food(kind: &MobKind) -> Option<&'static [&'static str]> {
    let names: &[&str] = match kind {
        MobKind::Cow | MobKind::Sheep | MobKind::Goat => &["minecraft:wheat"],
        MobKind::Pig => &["minecraft:carrot", "minecraft:potato", "minecraft:beetroot"],
        MobKind::Chicken => &[
            "minecraft:wheat_seeds",
            "minecraft:melon_seeds",
            "minecraft:pumpkin_seeds",
            "minecraft:beetroot_seeds",
            "minecraft:torchflower_seeds",
            "minecraft:pitcher_pod",
        ],
        MobKind::Horse => &[
            "minecraft:wheat",
            "minecraft:sugar",
            "minecraft:hay_block",
            "minecraft:apple",
            "minecraft:carrot",
            "minecraft:golden_carrot",
            "minecraft:golden_apple",
            "minecraft:enchanted_golden_apple",
        ],
        MobKind::Spec(spec) if spec.id == "rabbit" => &[
            "minecraft:carrot",
            "minecraft:golden_carrot",
            "minecraft:dandelion",
        ],
        MobKind::Spec(spec) if spec.id == "turtle" => &["minecraft:seagrass"],
        MobKind::Spec(spec) if spec.id == "frog" => &["minecraft:slime_ball"],
        MobKind::Spec(spec) if spec.id == "sniffer" => &["minecraft:torchflower_seeds"],
        _ => return None,
    };
    Some(names)
}

#[derive(Default)]
pub(crate) struct SheepCoat {
    pub(crate) color: u8,
    pub(crate) shorn: bool,
    grazing: Option<Grazing>,
}

struct Grazing {
    end: Instant,
    phase: GrazePhase,
}

enum GrazePhase {
    Chewing,
    Committing {
        position: [i32; 3],
        old: Material,
        result: oneshot::Receiver<Result<(), WorldError>>,
    },
    Done,
}

impl SheepCoat {
    pub(super) fn packet(&self, id: i32) -> Vec<u8> {
        pvp::sheep_coat(id, self.color, self.shorn)
    }

    pub(super) fn wool(&self) -> Option<Item> {
        (!self.shorn).then(|| Item::new(FIRST_WOOL + i32::from(self.color), 1, 0).unwrap())
    }

    pub(super) fn is_grazing(&self) -> bool {
        self.grazing.is_some()
    }
}

fn grazing_block(
    terrain: &TerrainSnapshot,
    position: [f64; 3],
) -> Option<([i32; 3], Material, Material)> {
    let feet = position.map(|axis| axis.floor() as i32);
    let above = terrain.block(feet);
    if matches!(
        above.info().name,
        "minecraft:short_grass"
            | "minecraft:short_dry_grass"
            | "minecraft:tall_dry_grass"
            | "minecraft:fern"
    ) {
        return Some((feet, above, Material::Air));
    }
    let ground = [feet[0], feet[1] - 1, feet[2]];
    (terrain.block(ground) == Material::GrassBlock).then_some((
        ground,
        Material::GrassBlock,
        Material::Dirt,
    ))
}

impl Mob {
    pub(super) fn tick_grazing(&mut self, id: i32, ctx: &WorldCtx, now: Instant) -> Vec<Vec<u8>> {
        if self.death_at.is_some() {
            return Vec::new();
        }
        let Some(coat) = &mut self.coat else {
            return Vec::new();
        };
        if let Some(grazing) = &mut coat.grazing {
            if matches!(grazing.phase, GrazePhase::Chewing) {
                if now < self.hurt_until {
                    coat.grazing = None;
                    return Vec::new();
                }
                if now >= grazing.end - Duration::from_millis(200) {
                    grazing.phase = GrazePhase::Done;
                    if let Some((position, old, new)) = grazing_block(&ctx.terrain, self.position) {
                        let (tx, result) = oneshot::channel();
                        if ctx
                            .blocks
                            .worlds
                            .submit_terrain(
                                ctx.blocks.handle,
                                vec![(position, new)],
                                false,
                                Some(vec![old]),
                                Reply::Control(tx),
                            )
                            .is_ok()
                        {
                            grazing.phase = GrazePhase::Committing {
                                position,
                                old,
                                result,
                            };
                        }
                    }
                }
            }
            let mut packets = Vec::new();
            if let GrazePhase::Committing {
                position,
                old,
                result,
            } = &mut grazing.phase
            {
                match result.try_recv() {
                    Ok(Ok(())) => {
                        packets.push(pvp::block_break_effect(*position, old.state()));
                        grazing.phase = GrazePhase::Done;
                        if coat.shorn {
                            coat.shorn = false;
                            packets.push(coat.packet(id));
                            return packets;
                        }
                    }
                    Ok(Err(_)) | Err(oneshot::error::TryRecvError::Closed) => {
                        grazing.phase = GrazePhase::Done
                    }
                    Err(oneshot::error::TryRecvError::Empty) => {}
                }
            }
            if now >= grazing.end && matches!(grazing.phase, GrazePhase::Done) {
                coat.grazing = None;
            }
            return packets;
        }
        if self.on_ground
            && now >= self.hurt_until
            && self.next_random().is_multiple_of(1000)
            && grazing_block(&ctx.terrain, self.position).is_some()
        {
            self.coat.as_mut().unwrap().grazing = Some(Grazing {
                end: now + Duration::from_secs(2),
                phase: GrazePhase::Chewing,
            });
            return vec![pvp::sheep_grazing(id)];
        }
        Vec::new()
    }
}

impl InstanceDir {
    pub(in crate::replication) fn mob_interact(
        &mut self,
        player: i32,
        target: i32,
        hand: u8,
        pose: EntitySnapshot,
        game: &mut State,
    ) -> bool {
        if !game.crafting
            || !matches!(game.mode, 0..=2)
            || game.item_config.policy == InventoryPolicy::ArenaKit
        {
            return false;
        }
        let Some(mob) = self.mobs.entities.get(&target) else {
            return false;
        };
        let reach = if game.mode == 1 { 5.0 } else { 3.0 };
        // `handleInteract` (`ServerGamePacketListenerImpl.java:2137`):
        // `isWithinEntityInteractionRange` — distance only, no block LOS.
        if !mob.viewers.contains(&player) || !mob.can_be_reached(pose, reach) {
            return false;
        }
        let slot = if hand == 0 {
            36 + usize::from(game.inventory.selected)
        } else {
            45
        };
        let held = game.inventory.slots[slot];
        // `AbstractCow.mobInteract` (`AbstractCow.java:96`): the bucket
        // fills only for an adult (`!isBaby()`); a baby falls through to
        // `super.mobInteract` (bucket is not food, nothing consumed).
        if mob.kind == MobKind::Cow && !mob.baby && held.id() == Item::Bucket.id() {
            return self.milk_cow(player, target, slot, pose, game);
        }
        // `Wolf.mobInteract` (`Wolf.java:441-493`): the taming/sitting
        // interaction below. LIMIT: tamed-wolf bone feeding, collar dyes
        // and body-armor equipping stay unmodelled.
        if mob.kind == MobKind::Wolf {
            return self.wolf_interact(player, target, slot, game);
        }
        // `NameTagItem.interactLivingEntity` (:14-31): a named tag on a
        // living mob sets the custom name, `Mob.setPersistenceRequired`
        // and consumes one. LIMIT: the index-3 OPTIONAL_COMPONENT name
        // sync stays unmodelled — persistence is server-side.
        if Some(held.id()) == smolmc_protocol_777::items::item_id("minecraft:name_tag")
            && held.custom_name().is_some()
        {
            let mob = self.mobs.entities.get_mut(&target).unwrap();
            mob.named = true;
            if game.mode != 1 {
                game.inventory.slots[slot].take(1);
                game.inventory.changed();
            }
            return true;
        }
        // `Creeper.mobInteract` (`Creeper.java:214-233`): a
        // `#creeper_igniters` item (flint and steel, fire charge) plays
        // its USE sound, `ignite()`s the creeper (swell dir 1) and
        // consumes/damages the item. LIMIT: the damageable-item wear is
        // unmodelled (creative keeps the tool either way).
        if mob.kind == MobKind::Creeper
            && (held.id() == Item::FlintAndSteel.id()
                || Some(held.id()) == smolmc_protocol_777::items::item_id("minecraft:fire_charge"))
        {
            {
                let m = self.mobs.entities.get_mut(&target).unwrap();
                m.ignited = true;
                if !m.swelling {
                    m.swelling = true;
                    m.swell_ticks = 0;
                }
            }
            let pos = self.mobs.entities[&target].position;
            let name = if held.id() == Item::FlintAndSteel.id() {
                "minecraft:item.flintandsteel.use"
            } else {
                "minecraft:item.firecharge.use"
            };
            let mut seed = [0u8; 8];
            let _ = openssl::rand::rand_bytes(&mut seed);
            // `Creeper.mobInteract` :220: pitch `random*0.4 + 0.8`; the
            // USE sound excludes the igniting player (`playSound(player)`).
            let pitch = 0.8 + ((i64::from_be_bytes(seed) >> 32) as f32 / u32::MAX as f32) * 0.4;
            let pkt = pvp::mob_sound(name, pos, i64::from_be_bytes(seed), true, pitch);
            let viewers: std::collections::HashSet<i32> = self.mobs.entities[&target]
                .viewers
                .iter()
                .copied()
                .filter(|v| *v != player)
                .collect();
            // `ignite()` flips DATA_SWELL_DIR to 1 and DATA_IS_IGNITED
            // (`Creeper.java:133-135`, data 16-18) — the meta syncs to
            // every tracker; only the USE sound excludes the igniter.
            let powered = self.mobs.entities[&target].powered;
            let mut all: std::collections::HashSet<i32> = viewers.clone();
            all.insert(player);
            self.broadcast_mob(&all, vec![pvp::creeper_meta(target, 1, powered, true)]);
            self.broadcast_mob(&viewers, vec![pkt]);
            if game.mode != 1 {
                // `Creeper.mobInteract` :224-228: a damageable igniter
                // takes `hurtAndBreak(1)` (creative keeps it), a plain
                // stack shrinks by one.
                if held.id() == Item::FlintAndSteel.id() {
                    let wear = crate::enchant::process_durability(game.inventory.slots[slot], 1);
                    game.inventory.slots[slot].wear(wear);
                } else {
                    game.inventory.slots[slot].take(1);
                }
                game.inventory.changed();
            }
            return true;
        }
        // `AgeableMob.mobInteract` (:66-99): a golden dandelion on an
        // unlocked baby toggles AGE_LOCKED, resets the age to the baby
        // start (`setAge(getBabyStartAge())` :85), opens the 40-tick
        // particle window, consumes one and plays USE/UNUSE at the mob's
        // block centre (PLAYERS, 1.0/1.0). LIMIT: `CANNOT_BE_AGE_LOCKED`
        // tag gate and `setPersistenceRequired` unmodelled.
        if Some(held.id()) == smolmc_protocol_777::items::item_id("minecraft:golden_dandelion")
            && mob.baby
            && mob.lock_timer == 0
        {
            let locked = {
                let mob = self.mobs.entities.get_mut(&target).unwrap();
                mob.age_locked = !mob.age_locked;
                mob.growth = 24000;
                mob.lock_timer = 40;
                mob.age_locked
            };
            if game.mode != 1 {
                game.inventory.slots[slot].take(1);
                game.inventory.changed();
            }
            let mut seed = [0u8; 8];
            let _ = openssl::rand::rand_bytes(&mut seed);
            let block_centre = self.mobs.entities[&target]
                .position
                .map(|v| v.floor() + 0.5);
            let name = if locked {
                "minecraft:item.golden_dandelion.use"
            } else {
                "minecraft:item.golden_dandelion.unuse"
            };
            let viewers = self.mobs.entities[&target].viewers.clone();
            self.broadcast_mob(
                &viewers,
                vec![
                    // `setAgeLockedData` flips the synced AGE_LOCKED flag
                    // (`AgeableMob.java:84,156-158`) before the sound.
                    super::age_locked_meta(target, locked),
                    pvp::positioned_sound(
                        name,
                        block_centre,
                        i64::from_be_bytes(seed),
                        7,
                        1.0,
                        1.0,
                    ),
                ],
            );
            return true;
        }
        // `Animal.mobInteract` (`Animal.java`): an adult animal accepts its
        // `tags/item/<species>_food.json` food — consume one from the actual
        // hand, `setInLove` (NBT `InLove = 600`) and broadcast
        // `EntityEvent 18` (IN_LOVE) to trackers. An already-in-love adult
        // fails `canFallInLove` and feeds nothing.
        if breeding_food(&mob.kind).is_some_and(|food| {
            food.iter()
                .any(|name| smolmc_protocol_777::items::item_id(name) == Some(held.id()))
        }) {
            if mob.baby && !mob.age_locked {
                // `Animal.mobInteract` (:152-158) -> `canAgeUp`: a forced
                // feed adds `(int)((float)(remaining/20) * 0.1)` seconds
                // (`ageUp` :116-127, cow `getSpeedUpSecondsWhenFeeding`
                // :277-279) and opens the 40-tick HAPPY_VILLAGER window
                // only when the timer is closed (:129-132). LIMIT: the
                // eating sound is unasserted by the rows.
                let flip = {
                    let mob = self.mobs.entities.get_mut(&target).unwrap();
                    let secs = ((mob.growth / 20) as f32 * 0.1) as i32;
                    mob.growth = (mob.growth - secs * 20).max(0);
                    let flip = mob.growth == 0;
                    if flip {
                        mob.baby = false;
                    }
                    if mob.forced_timer == 0 {
                        mob.forced_timer = 40;
                    }
                    flip
                };
                if flip {
                    let viewers = self.mobs.entities[&target].viewers.clone();
                    self.broadcast_mob(&viewers, vec![super::baby_meta(target, false)]);
                }
                if game.mode != 1 {
                    game.inventory.slots[slot].take(1);
                    game.inventory.changed();
                }
                return true;
            }
            // `Animal.mobInteract`: `age == 0 && canFallInLove()` — a
            // locked baby or a post-breed-cooldown adult (`setAge(6000)`)
            // feeds nothing.
            if mob.in_love > 0 || mob.breed_cd > 0 {
                return false;
            }
            let mob = self.mobs.entities.get_mut(&target).unwrap();
            mob.in_love = 600;
            let viewers = mob.viewers.clone();
            if game.mode != 1 {
                game.inventory.slots[slot].take(1);
                game.inventory.changed();
            }
            self.broadcast_mob(&viewers, vec![pvp::entity_event(target, 18)]);
            return true;
        }
        let Some(coat) = &mob.coat else {
            return false;
        };
        let Some(wool) = coat.wool() else {
            return false;
        };
        if held.id() == Item::Shears.id() {
            return self.shear_sheep(player, target, hand, slot, wool, game);
        }
        let Ok(color) = u8::try_from(held.id() - FIRST_DYE) else {
            return false;
        };
        if color > 15 || color == coat.color {
            return false;
        }
        let mob = self.mobs.entities.get_mut(&target).unwrap();
        let coat = mob.coat.as_mut().unwrap();
        coat.color = color;
        let coat_packet = coat.packet(target);
        let viewers = mob.viewers.clone();
        if game.mode != 1 {
            game.inventory.slots[slot].take(1);
            game.inventory.changed();
        }
        self.broadcast_mob(&viewers, vec![coat_packet]);
        self.livestock_sound(&viewers, player, "minecraft:item.dye.use", target);
        true
    }

    fn milk_cow(
        &mut self,
        player: i32,
        target: i32,
        slot: usize,
        pose: EntitySnapshot,
        game: &mut State,
    ) -> bool {
        if game.mode == 1 {
            if !game.inventory.slots[9..46].contains(&Item::MilkBucket) {
                game.inventory.insert(Item::MilkBucket);
            }
        } else if game.inventory.slots[slot].count() == 1 {
            game.inventory.slots[slot] = Item::MilkBucket;
            game.inventory.changed();
        } else if game.inventory.slots[9..45].contains(&Item::Empty) {
            game.inventory.slots[slot].take(1);
            game.inventory.insert(Item::MilkBucket);
        } else {
            let Some(reservation) = self.reserve_item(game.item_config) else {
                return false;
            };
            game.inventory.slots[slot].take(1);
            game.inventory.changed();
            let direction = crate::gameplay::yaw_axes(pose.rotation[0]);
            self.item_spawn(
                Item::MilkBucket,
                [pose.position[0], pose.position[1] + 1.32, pose.position[2]],
                [direction[0] * 0.3, 0.1, direction[1] * 0.3],
                Duration::from_secs(2),
                reservation,
            );
        }
        let viewers = &self.mobs.entities[&target].viewers;
        self.livestock_sound(viewers, player, "minecraft:entity.cow.milk", target);
        true
    }

    fn shear_sheep(
        &mut self,
        player: i32,
        target: i32,
        hand: u8,
        slot: usize,
        wool: Item,
        game: &mut State,
    ) -> bool {
        let count = 1 + self.mobs.entities.get_mut(&target).unwrap().next_random() % 3;
        // Reserve the entire shear before changing the coat or spending durability.
        let Some(reservations) = (0..count)
            .map(|_| self.reserve_item(game.item_config))
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        let mob = self.mobs.entities.get_mut(&target).unwrap();
        let coat = mob.coat.as_mut().unwrap();
        coat.shorn = true;
        let coat_packet = coat.packet(target);
        let viewers = mob.viewers.clone();
        let position = mob.position;
        let mut velocities = [[0.; 3]; 3];
        for velocity in velocities.iter_mut().take(count as usize) {
            let jitter = |value| f64::from(value) / 255.0;
            *velocity = [
                (jitter(mob.next_u8()) - jitter(mob.next_u8())) * 0.1,
                0.2 + jitter(mob.next_u8()) * 0.05,
                (jitter(mob.next_u8()) - jitter(mob.next_u8())) * 0.1,
            ];
        }
        if game.mode != 1 {
            game.inventory.slots[slot].wear(1);
            game.inventory.changed();
        }
        self.broadcast_mob(&viewers, vec![coat_packet]);
        self.broadcast_critical(player, vec![pvp::swing(player, hand)], true);
        self.sim_sound_near(position, "minecraft:entity.sheep.shear", 1.0);
        for (reservation, velocity) in reservations.into_iter().zip(velocities) {
            self.item_spawn(
                wool,
                [position[0], position[1] + 1.0, position[2]],
                velocity,
                Duration::from_millis(500),
                reservation,
            );
        }
        true
    }

    fn livestock_sound(
        &self,
        viewers: &std::collections::HashSet<i32>,
        except: i32,
        sound: &str,
        entity: i32,
    ) {
        // `ServerLevel.playSeededSound(except, entity, …)`: these entity
        // interactions broadcast a `ClientboundSoundEntityPacket` keyed on the
        // interacting entity (not a positional packet), source `SoundSource.PLAYERS`
        // (ordinal 7), volume/pitch 1.0, to every tracker except the actor.
        let mut seed = [0; 8];
        let _ = openssl::rand::rand_bytes(&mut seed);
        let packet: std::sync::Arc<[Vec<u8>]> = std::sync::Arc::from([pvp::sound_entity(
            sound,
            entity,
            i64::from_be_bytes(seed),
            7,
            1.0,
            1.0,
        )]);
        let now = Instant::now();
        for &viewer in viewers {
            if viewer != except && self.members.contains_key(&viewer) {
                self.critical(
                    viewer,
                    Delivery::Packets {
                        entity: None,
                        packets: packet.clone(),
                        at: now,
                    },
                );
            }
        }
    }

    /// `Wolf.mobInteract` (`Wolf.java:441-493`) + `tryToTame` (:495-506):
    /// an untamed wolf eats a bone — `random.nextInt(3) == 0` tames
    /// (`tame` -> `setTame(true, true)` flag `0x04|0x01` sitting on tame,
    /// owner UUID index 19, `applyTamingSideEffects` :420-427 health 40,
    /// event 7 hearts) else event 6 smoke. A tamed wolf toggles its
    /// sitting pose for its owner (:468-475 via `super.mobInteract`).
    fn wolf_interact(&mut self, player: i32, target: i32, slot: usize, game: &mut State) -> bool {
        let held = game.inventory.slots[slot];
        let tamed = self.mobs.entities[&target].tamed;
        if !tamed {
            // :487-491: bone on an untamed, non-angry wolf.
            if held.id() != Item::Bone.id() {
                return false;
            }
            if game.mode != 1 {
                game.inventory.slots[slot].take(1);
                game.inventory.changed();
            }
            let success = {
                let m = self.mobs.entities.get_mut(&target).unwrap();
                m.next_u8().is_multiple_of(3)
            };
            if success {
                let owner_uuid = self.members[&player].profile.uuid;
                let sync = {
                    let m = self.mobs.entities.get_mut(&target).unwrap();
                    m.tamed = true;
                    m.sitting = true;
                    m.owner = Some(player);
                    m.owner_uuid = owner_uuid;
                    m.health = 40.0;
                    (m.health, m.viewers.clone())
                };
                let viewers = sync.1;
                self.broadcast_mob(
                    &viewers,
                    vec![
                        super::tamable_flags_meta(target, true, true),
                        super::owner_uuid_meta(target, owner_uuid),
                        pvp::metadata(target, sync.0),
                        // `tryToTame` success: broadcastEntityEvent(7) —
                        // `handleEntityEvent` (:110-118) hearts.
                        pvp::entity_event(target, 7),
                    ],
                );
            } else {
                // `tryToTame` failure: broadcastEntityEvent(6) — smoke.
                let viewers = self.mobs.entities[&target].viewers.clone();
                self.broadcast_mob(&viewers, vec![pvp::entity_event(target, 6)]);
            }
            return true;
        }
        // :468-475: `super.mobInteract` consumes no action for the owner
        // -> `setOrderedToSit(!isOrderedToSit())`.
        if self.mobs.entities[&target].owner != Some(player) {
            return false;
        }
        let sitting = {
            let m = self.mobs.entities.get_mut(&target).unwrap();
            m.sitting = !m.sitting;
            m.sitting
        };
        let viewers = self.mobs.entities[&target].viewers.clone();
        self.broadcast_mob(
            &viewers,
            vec![super::tamable_flags_meta(target, true, sitting)],
        );
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gameplay::{BlockOwner, ItemConfig};
    use smolmc_world::{BuiltinPreset, WorldProfile, generate_world};
    use std::sync::Arc;

    #[tokio::test]
    async fn grazing_waits_for_the_grass_edit_before_regrowing_wool() {
        let (base, _) = generate_world(BuiltinPreset::Flat, 0).unwrap();
        let position = [8.5, 64., 8.5];
        let ground = [8, 63, 8];
        let service = crate::Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            base.clone(),
            position,
        )
        .unwrap();
        let world = service.default_world().unwrap();
        let membership = service.worlds.attach(1, world).unwrap();
        let ctx = WorldCtx {
            terrain: TerrainSnapshot {
                base,
                overlay: membership.terrain.borrow().clone(),
            },
            blocks: BlockOwner {
                terrain: membership.terrain.clone(),
                worlds: service.worlds.clone(),
                handle: world,
            },
            item_config: ItemConfig::default(),
            chests: None,
            furnaces: None,
        };
        let now = Instant::now();
        let mut dir = InstanceDir::new(Arc::default());
        let sheep = dir
            .sim_spawn_mob(MobKind::Sheep, position, None, None, now)
            .unwrap();
        let mob = dir.mobs.entities.get_mut(&sheep).unwrap();
        let deadline = now + Duration::from_millis(200);
        let coat = mob.coat.as_mut().unwrap();
        coat.color = 14;
        coat.shorn = true;
        coat.grazing = Some(Grazing {
            end: deadline,
            phase: GrazePhase::Chewing,
        });

        assert!(mob.tick_grazing(sheep, &ctx, now).is_empty());
        assert!(mob.coat.as_ref().unwrap().shorn);
        let packets = tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                let packets = mob.tick_grazing(sheep, &ctx, Instant::now());
                if !packets.is_empty() {
                    break packets;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(
            packets,
            vec![
                pvp::block_break_effect(ground, Material::GrassBlock.state()),
                pvp::sheep_coat(sheep, 14, false)
            ]
        );
        assert_eq!(
            membership.terrain.borrow().override_at(ground),
            Some(Material::Dirt)
        );
        assert_eq!(
            mob.coat.as_ref().unwrap().wool(),
            Item::named("minecraft:red_wool", 1)
        );

        // Force the next attempt to read the old grass snapshot. The commit must reject it.
        let now = Instant::now();
        let coat = mob.coat.as_mut().unwrap();
        coat.shorn = true;
        coat.grazing = Some(Grazing {
            end: now + Duration::from_millis(200),
            phase: GrazePhase::Chewing,
        });
        assert!(mob.tick_grazing(sheep, &ctx, now).is_empty());
        assert!(mob.coat.as_ref().unwrap().shorn);
        assert_eq!(
            membership.terrain.borrow().override_at(ground),
            Some(Material::Dirt)
        );
    }
}
