//! Optional operator checkpoints of one imported world's committed block overlay.
mod item_section;
mod level_rules;
use crate::{Material, Service, WorldHandle, wire::PROTOCOL_VERSION};
use item_section::Items;
use openssl::sha::{Sha256, sha256};
use smolmc_world::{Feature, InstanceOverlay};
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::Arc,
};

const BLOCK_MAGIC: &[u8; 8] = b"SMOLWS01";
const ITEM_MAGIC: &[u8; 8] = b"SMOLWS02";
const CRAFT_MAGIC: &[u8; 8] = b"SMOLWS03";
const FURNACE_MAGIC: &[u8; 8] = b"SMOLWS04";
const MULTI_FURNACE_MAGIC: &[u8; 8] = b"SMOLWS05";
const MULTI_CHEST_MAGIC: &[u8; 8] = b"SMOLWS06";
const SURVIVAL_MAGIC: &[u8; 8] = b"SMOLWS07";
/// V7 plus per-player game modes, experience, flight and forced spawn.
const PLAYER_STATE_MAGIC: &[u8; 8] = b"SMOLWS08";
/// V8 plus the persisted `FoodData` fields (`foodExhaustionLevel`,
/// `foodTickTimer` — `FoodData.java:81-93`) per player.
const FOOD_PERSIST_MAGIC: &[u8; 8] = b"SMOLWS09";
/// V9 plus each player's saved live pose (`SavedPosition` Pos/Rotation,
/// `ServerPlayer.java:2509-2514`, written by `Entity.java:2246,2250` and
/// `ServerPlayer.java:481`): the pose at save time, restored on join via
/// `PrepareSpawnTask`'s `snapTo` before `placeNewPlayer`.
const POSITION_MAGIC: &[u8; 8] = b"SMOLWS10";

/// V10 plus per-furnace `cookingTotalTime`, bench type and speed
/// multiplier state (`AbstractFurnaceBlockEntity.saveAdditional`:
/// `cooking_total_time`, block entity type, `speed_multiplier`).
const FURNACE_EXT_MAGIC: &[u8; 8] = b"SMOLWS11";

/// V11 plus each player's `ServerRecipeBook` state (known/highlighted recipe
/// display ids and the four `(open, filtering)` settings). Vanilla persists
/// this through the advancements NBT; SmolMC saves it directly.
const RECIPE_BOOK_MAGIC: &[u8; 8] = b"SMOLWS12";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Format {
    V1,
    V2,
    V3,
    V4,
    V5,
    V6,
    V7,
    V8,
    V9,
    V10,
    V11,
    V12,
}

impl Format {
    fn magic(self) -> &'static [u8; 8] {
        match self {
            Self::V1 => BLOCK_MAGIC,
            Self::V2 => ITEM_MAGIC,
            Self::V3 => CRAFT_MAGIC,
            Self::V4 => FURNACE_MAGIC,
            Self::V5 => MULTI_FURNACE_MAGIC,
            Self::V6 => MULTI_CHEST_MAGIC,
            Self::V7 => SURVIVAL_MAGIC,
            Self::V8 => PLAYER_STATE_MAGIC,
            Self::V9 => FOOD_PERSIST_MAGIC,
            Self::V10 => POSITION_MAGIC,
            Self::V11 => FURNACE_EXT_MAGIC,
            Self::V12 => RECIPE_BOOK_MAGIC,
        }
    }

    fn from_magic(magic: &[u8]) -> Option<Self> {
        match magic {
            b"SMOLWS01" => Some(Self::V1),
            b"SMOLWS02" => Some(Self::V2),
            b"SMOLWS03" => Some(Self::V3),
            b"SMOLWS04" => Some(Self::V4),
            b"SMOLWS05" => Some(Self::V5),
            b"SMOLWS06" => Some(Self::V6),
            b"SMOLWS07" => Some(Self::V7),
            b"SMOLWS08" => Some(Self::V8),
            b"SMOLWS09" => Some(Self::V9),
            b"SMOLWS10" => Some(Self::V10),
            b"SMOLWS11" => Some(Self::V11),
            b"SMOLWS12" => Some(Self::V12),
            _ => None,
        }
    }
}
const FOOTER: usize = 32;
const HEADER: usize = 8 + 4 + 32 + 4;
const RECORD: usize = 16;
const MAX_EDITS: usize = 65_536;
const MAX_BYTES: usize = HEADER + MAX_EDITS * RECORD + item_section::MAX_BYTES + FOOTER;
const CHECKPOINT: &str = "world.smol";
const STAGING: &str = ".world.next";
const LOCK: &str = ".writer.lock";
type Edit = ([i32; 3], Material);

pub struct WorldSave {
    directory: PathBuf,
    template: [u8; 32],
    server: [u8; 16],
    in_flight: Arc<tokio::sync::Mutex<()>>,
    _lock: File,
}

pub struct SaveReceipt {
    pub world: WorldHandle,
    pub edits: usize,
    pub bytes: usize,
}

impl WorldSave {
    /// Open an exclusive save directory and restore before publishing the Service.
    pub fn open(
        service: &mut Service,
        source: &Path,
        directory: &Path,
    ) -> io::Result<(Self, usize)> {
        Self::open_with_chest(service, source, directory, None)
    }

    pub fn open_with_chest(
        service: &mut Service,
        source: &Path,
        directory: &Path,
        chest_position: Option<[i32; 3]>,
    ) -> io::Result<(Self, usize)> {
        Self::open_with_containers(service, source, directory, chest_position, None)
    }

    pub fn open_with_containers(
        service: &mut Service,
        source: &Path,
        directory: &Path,
        chest_position: Option<[i32; 3]>,
        furnace_position: Option<[i32; 3]>,
    ) -> io::Result<(Self, usize)> {
        Self::open_with_source(
            service,
            Some(source),
            directory,
            chest_position,
            furnace_position,
        )
    }

    pub fn open_with_source(
        service: &mut Service,
        source: Option<&Path>,
        directory: &Path,
        chest_position: Option<[i32; 3]>,
        furnace_position: Option<[i32; 3]>,
    ) -> io::Result<(Self, usize)> {
        let handle = service.default_world().map_err(world_error)?;
        let profile = service
            .world_resources(handle)
            .map_err(world_error)?
            .profile;
        if service.list_worlds().len() != 1 || !profile.enabled(Feature::WorldEdits) {
            return Err(input("world save requires one editable imported instance"));
        }
        let base = service
            .imported_terrain()
            .ok_or_else(|| input("world save requires imported terrain"))?;
        if let Some(position) = chest_position
            && (!profile.enabled(Feature::BlockInteractions) || !base.bounds.contains(position))
        {
            return Err(input(
                "storage chest needs a position inside a build-enabled imported crop",
            ));
        }
        if let Some(position) = furnace_position
            && (!profile.enabled(Feature::BlockInteractions)
                || !base.bounds.contains(position)
                || chest_position == Some(position))
        {
            return Err(input(
                "furnace needs its own position inside a build-enabled imported crop",
            ));
        }
        let name = directory
            .file_name()
            .ok_or_else(|| input("world save needs a named directory"))?;
        let parent = directory
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .canonicalize()?;
        let directory = parent.join(name);
        if source
            .map(fs::canonicalize)
            .transpose()?
            .is_some_and(|src| directory.starts_with(src))
            || base
                .source_files
                .iter()
                .filter_map(|p| p.parent())
                .any(|p| directory.starts_with(p))
        {
            return Err(input(
                "world save directory must be outside the source world and its regions",
            ));
        }
        match fs::symlink_metadata(&directory) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(input("world save path must be a directory")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                DirBuilder::new().mode(0o700).create(&directory)?;
                sync_directory(&parent)?;
            }
            Err(e) => return Err(e),
        }
        let path = directory.join(LOCK);
        regular_or_missing(&path)?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(path)?;
        lock.try_lock()
            .map_err(|e| io::Error::other(format!("world save writer lock: {e}")))?;
        let store = Self {
            directory,
            template: fingerprint(service)?,
            server: service.server_id(),
            in_flight: Arc::default(),
            _lock: lock,
        };
        if let Some(level) =
            level_rules::restore(&store.directory, &crate::gamerules::of(handle.id))?
        {
            service
                .commands
                .env
                .world(handle.id)
                .restore_level(&level, tokio::time::Instant::now());
        }
        let (mut edits, items) = store.read()?;
        let restored_edits = edits.len();
        let had_item_section = items.is_some();
        let mut items = items.unwrap_or_else(Items::empty);
        let items_enabled = service
            .items
            .get()
            .is_some_and(|c| c.policy != crate::gameplay::InventoryPolicy::ArenaKit);
        if let Some(position) = items.chest_anchor {
            match chest_position {
                None => return Err(input("checkpoint requires its configured --storage-chest")),
                Some(configured) if configured != position => {
                    return Err(input("storage chest position differs from the checkpoint"));
                }
                Some(_) => {}
            }
        }
        if let Some(origin) = items.furnace_origin {
            match furnace_position {
                None => return Err(input("checkpoint requires its configured --furnace")),
                Some(configured) if configured != origin => {
                    return Err(input("furnace position differs from the checkpoint"));
                }
                Some(_) => {}
            }
        } else if ((had_item_section
            && items.chest_anchor.is_none()
            && items.furnace_origin.is_none())
            || !items.furnaces.is_empty()
            || (items.chest_anchor.is_none() && !items.chests.is_empty()))
            && !(service.crafting && items_enabled)
        {
            return Err(input(
                "checkpoint requires --crafting and an item inventory policy",
            ));
        }
        if let Some(position) = chest_position
            && items.chest_anchor.is_none()
        {
            install_anchor(
                &mut edits,
                base.material(position),
                position,
                Material::StorageChest,
            )
            .map_err(|()| input("storage chest needs an unoccupied block position"))?;
            items.chest_anchor = Some(position);
            if !items.chests.iter().any(|&(at, _)| at == position) {
                if items.chests.len() >= crate::storage::MAX_CHESTS {
                    return Err(input("world save chest capacity"));
                }
                items.chests.push((position, Default::default()));
                items.chests.sort_unstable_by_key(|(at, _)| *at);
            }
        }
        if let Some(position) = furnace_position
            && items.furnace_origin.is_none()
        {
            install_anchor(
                &mut edits,
                base.material(position),
                position,
                Material::Furnace,
            )
            .map_err(|()| input("furnace needs an unoccupied block position"))?;
            items.furnace_origin = Some(position);
            if !items.furnaces.iter().any(|&(at, _)| at == position) {
                if items.furnaces.len() >= crate::furnace::MAX_FURNACES {
                    return Err(input("world save furnace capacity"));
                }
                items.furnaces.push((position, Default::default()));
                items.furnaces.sort_unstable_by_key(|(at, _)| *at);
            }
        }
        for &(at, _) in &items.chests {
            if !base.bounds.contains(at)
                || items.furnaces.iter().any(|&(f, _)| f == at)
                || !edits
                    .binary_search_by_key(&at, |(position, _)| *position)
                    .map_or_else(|_| base.material(at), |index| edits[index].1)
                    .is_chest()
            {
                return Err(invalid("checkpoint chest does not match the block overlay"));
            }
        }
        for &(at, _) in &items.furnaces {
            if !base.bounds.contains(at)
                || chest_position == Some(at)
                || items.chests.iter().any(|&(c, _)| c == at)
                || !edits
                    .binary_search_by_key(&at, |(position, _)| *position)
                    .map_or_else(|_| base.material(at), |index| edits[index].1)
                    .is_furnace()
            {
                return Err(invalid(
                    "checkpoint furnace does not match the block overlay",
                ));
            }
        }
        let lit_emitters: Vec<_> = items
            .furnaces
            .iter()
            .filter(|(_, snapshot)| snapshot.burn_left > 0)
            .map(|&(at, _)| (at, crate::furnace::LIT_EMISSION))
            .collect();
        let keep_chests = chest_position.is_some()
            || (service.crafting && items_enabled)
            || !items.chests.is_empty();
        let keep_furnaces = furnace_position.is_some()
            || (service.crafting && items_enabled)
            || !items.furnaces.is_empty();
        let saved_containers = if keep_chests || keep_furnaces {
            Some(items.restore_containers_and_players(service))
        } else {
            None
        };
        let worlds = Arc::get_mut(&mut service.worlds)
            .ok_or_else(|| input("world save restore must run before world startup"))?;
        worlds
            .restore_imported_blocks_with_lights(handle, &edits, &lit_emitters)
            .map_err(world_error)?;
        if let Some(position) = chest_position {
            worlds.protect_container(handle, position);
        }
        if let Some((saved_chests, saved_furnaces)) = saved_containers {
            if keep_chests {
                let chests = Arc::new(crate::storage::Chests::new(handle, saved_chests));
                service.persistent_chests = Some(handle);
                service.worlds.register_chests(handle, chests, true);
            }
            if keep_furnaces {
                let furnaces = Arc::new(crate::furnace::Furnaces::new(handle, saved_furnaces));
                service.persistent_furnaces = Some(handle);
                service.worlds.register_furnaces(handle, furnaces, true);
            }
        }
        Ok((store, restored_edits))
    }

    pub async fn checkpoint(self: &Arc<Self>, service: &Service) -> io::Result<SaveReceipt> {
        if service.server_id() != self.server {
            return Err(input("world save belongs to a different server"));
        }
        let in_flight = Arc::clone(&self.in_flight).try_lock_owned().map_err(|_| {
            io::Error::new(io::ErrorKind::WouldBlock, "world save already in progress")
        })?;
        let world = service.default_world().map_err(world_error)?;
        let (snapshot, items) =
            if service.persistent_chests.is_some() || service.persistent_furnaces.is_some() {
                let (snapshot, items) = Items::capture(service, world)?;
                (snapshot, Some(items))
            } else {
                (
                    service
                        .worlds
                        .terrain_snapshot(world)
                        .map_err(world_error)?,
                    None,
                )
            };
        let edits = snapshot.edit_count();
        let rules = crate::gamerules::of(world.id);
        let frozen = !rules.bool(crate::gamerules::Rule::AdvanceTime);
        let saved = service
            .commands
            .env
            .world(world.id)
            .level_save(tokio::time::Instant::now(), frozen);
        let level = level_rules::encode(&rules, Some(&saved));
        let store = Arc::clone(self);
        let bytes = tokio::task::spawn_blocking(move || {
            let _in_flight = in_flight;
            let bytes = store.write(&snapshot, items.as_ref())?;
            level_rules::write(&store.directory, &level)?;
            Ok::<_, io::Error>(bytes)
        })
        .await
        .map_err(io::Error::other)??;
        Ok(SaveReceipt {
            world,
            edits,
            bytes,
        })
    }

    fn read(&self) -> io::Result<(Vec<Edit>, Option<Items>)> {
        let path = self.directory.join(CHECKPOINT);
        if !regular_or_missing(&path)? {
            return Ok((Vec::new(), None));
        }
        let file = File::open(path)?;
        let length = file.metadata()?.len();
        if !(HEADER as u64 + FOOTER as u64..=MAX_BYTES as u64).contains(&length) {
            return Err(invalid("world save file size is outside its budget"));
        }
        let mut bytes = Vec::with_capacity(length as usize);
        file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
        decode(&bytes, self.template)
    }

    fn write(&self, snapshot: &InstanceOverlay, items: Option<&Items>) -> io::Result<usize> {
        let bytes = encode(snapshot, self.template, items)?;
        let checkpoint = self.directory.join(CHECKPOINT);
        regular_or_missing(&checkpoint)?;
        let staging = self.directory.join(STAGING);
        if regular_or_missing(&staging)? {
            // Only the lock owner can discard an interrupted write in this slot.
            fs::remove_file(&staging)?;
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&staging)?;
        let result = (|| {
            file.write_all(&bytes)?;
            file.sync_all()?;
            fs::rename(&staging, &checkpoint)?;
            sync_directory(&self.directory)?;
            Ok(bytes.len())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&staging);
        }
        result
    }
}

fn install_anchor(
    edits: &mut Vec<Edit>,
    base: Material,
    position: [i32; 3],
    block: Material,
) -> Result<(), ()> {
    match edits.binary_search_by_key(&position, |(position, _)| *position) {
        Ok(at) if edits[at].1 == block => {}
        Ok(at) if edits[at].1.air() => edits[at].1 = block,
        Err(at) if base.air() => edits.insert(at, (position, block)),
        Err(_) if base == block => {}
        _ => return Err(()),
    }
    Ok(())
}

fn fingerprint(service: &Service) -> io::Result<[u8; 32]> {
    let base = service
        .imported_terrain()
        .ok_or_else(|| input("world save requires imported terrain"))?;
    let chunks = service
        .imported_chunks
        .as_ref()
        .ok_or_else(|| input("world save requires imported chunks"))?;
    let mut hash = Sha256::new();
    hash.update(b"SmolMC world save template 1");
    hash.update(&PROTOCOL_VERSION.to_be_bytes());
    for axis in base.bounds.min.into_iter().chain(base.bounds.max) {
        hash.update(&axis.to_be_bytes());
    }
    // Cached immutable packets include exact coordinates, states, biomes and
    // lighting. Hash the imported view, independent of paths and Anvil timestamps.
    let mut scratch = Vec::new();
    for pos in base.bounds.chunks() {
        let packet = chunks
            .fingerprint_packet(pos, &mut scratch)
            .ok_or_else(|| invalid("missing imported chunk for world save"))?;
        hash.update(&(packet.len() as u32).to_be_bytes());
        hash.update(packet);
    }
    Ok(hash.finish())
}

fn encode(
    snapshot: &InstanceOverlay,
    template: [u8; 32],
    items: Option<&Items>,
) -> io::Result<Vec<u8>> {
    let count = snapshot.edit_count();
    if count > MAX_EDITS {
        return Err(invalid("too many world save block edits"));
    }
    let mut edits: Vec<_> = snapshot.edits().collect();
    edits.sort_unstable_by_key(|edit| edit.0);
    let mut bytes = Vec::with_capacity(HEADER + count * RECORD + FOOTER);
    let crafting = items.is_some_and(Items::has_crafting_inputs);
    let format = items.map_or(Format::V1, |items| items.format(crafting));
    bytes.extend(format.magic());
    bytes.extend(PROTOCOL_VERSION.to_be_bytes());
    bytes.extend(template);
    bytes.extend((count as u32).to_be_bytes());
    for (pos, material) in edits {
        for number in pos.into_iter().chain([material.state()]) {
            bytes.extend(number.to_be_bytes());
        }
    }
    if let Some(items) = items {
        items.encode(&mut bytes, crafting, format)?;
    }
    bytes.extend(sha256(&bytes));
    Ok(bytes)
}

fn decode(bytes: &[u8], template: [u8; 32]) -> io::Result<(Vec<Edit>, Option<Items>)> {
    if !(HEADER + FOOTER..=MAX_BYTES).contains(&bytes.len()) {
        return Err(invalid("world save file size is outside its budget"));
    }
    let Some(format) = Format::from_magic(&bytes[..8]) else {
        return Err(invalid("unsupported world save format or protocol"));
    };
    if bytes[8..12] != PROTOCOL_VERSION.to_be_bytes() {
        return Err(invalid("unsupported world save format or protocol"));
    }
    let count = u32::from_be_bytes(bytes[44..48].try_into().unwrap()) as usize;
    let end_of_blocks = HEADER + count * RECORD;
    if count > MAX_EDITS
        || bytes.len() < end_of_blocks + FOOTER
        || (format == Format::V1 && bytes.len() != end_of_blocks + FOOTER)
    {
        return Err(invalid("invalid world save record count"));
    }
    let (body, checksum) = bytes.split_at(bytes.len() - FOOTER);
    if sha256(body) != checksum {
        return Err(invalid("world save checksum mismatch"));
    }
    if body[12..44] != template {
        return Err(invalid("world save template fingerprint mismatch"));
    }
    let edits = body[HEADER..end_of_blocks]
        .as_chunks::<RECORD>()
        .0
        .iter()
        .map(|record| {
            let [x, y, z, state] = record.as_chunks::<4>().0.try_into().unwrap();
            let material = Material::from_state(i32::from_be_bytes(state))
                .ok_or_else(|| invalid("unknown world save block state"))?;
            Ok(([x, y, z].map(i32::from_be_bytes), material))
        })
        .collect::<io::Result<Vec<_>>>()?;
    let items = (format != Format::V1)
        .then(|| Items::decode(&body[end_of_blocks..], format))
        .transpose()?;
    Ok((edits, items))
}

fn regular_or_missing(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => Ok(true),
        Ok(_) => Err(invalid("world save storage entry must be a regular file")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

fn sync_directory(directory: &Path) -> io::Result<()> {
    File::open(directory)?.sync_all()
}

fn input(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn world_error(error: smolmc_world::WorldError) -> io::Error {
    invalid(&format!("world save terrain: {error:?}"))
}
