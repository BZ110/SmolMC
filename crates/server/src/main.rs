//! Thin composition root: bounded networking, sessions and explicit worlds; no JVM.
use smolmc_network::{Config, Metrics, serve_with};
use smolmc_sessions::{Service, world_save::WorldSave};
use std::{io, net::SocketAddr, sync::Arc};
use tokio::net::TcpListener;

async fn operator_saves(
    service: Arc<Service>,
    store: Arc<WorldSave>,
    mut trigger: tokio::signal::unix::Signal,
    autosave_secs: u64,
    mut stop: tokio::sync::oneshot::Receiver<()>,
) {
    let mut interval = (autosave_secs > 0).then(|| {
        let mut iv = tokio::time::interval(std::time::Duration::from_secs(autosave_secs));
        iv.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        iv
    });
    if let Some(iv) = &mut interval {
        // Skip initial immediate tick at startup.
        iv.tick().await;
    }
    // `/save-all` requests a checkpoint; `/save-off` pauses the periodic one.
    let requests = service.save_requests();
    loop {
        tokio::select! {
            biased;
            _ = &mut stop => break,
            signal = trigger.recv() => if signal.is_none() { break },
            _ = requests.notified() => {},
            _ = async {
                match &mut interval {
                    Some(iv) => {
                        iv.tick().await;
                    }
                    None => std::future::pending::<()>().await,
                }
            } => if !service.autosave_enabled() { continue },
        }
        let start = std::time::Instant::now();
        let mut result = store.checkpoint(&service).await;
        for _ in 0..20 {
            if !result
                .as_ref()
                .is_err_and(|error| error.kind() == io::ErrorKind::WouldBlock)
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            result = store.checkpoint(&service).await;
        }
        match result {
            Ok(save) => eprintln!(
                "world_save status=saved world={} generation={} edits={} bytes={} elapsed_ms={}",
                save.world.id.0,
                save.world.generation,
                save.edits,
                save.bytes,
                start.elapsed().as_millis(),
            ),
            Err(error) => eprintln!("world_save status=failed reason={error}"),
        }
    }
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("install SIGTERM handler");
        tokio::select! {
            result = tokio::signal::ctrl_c() => result.expect("install Ctrl-C handler"),
            _ = term.recv() => {},
        }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c()
        .await
        .expect("install Ctrl-C handler");
}

fn main() -> io::Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(4)
        .thread_keep_alive(std::time::Duration::from_secs(2))
        .build()?
        .block_on(run())
}
async fn run() -> io::Result<()> {
    let mut bind: Option<SocketAddr> = None;
    let mut properties_path = std::path::PathBuf::from("server.properties");
    let mut config = Config {
        max_connections: 512,
        ..Config::default()
    };
    let mut instances = 1usize;
    let mut import_path = None;
    let mut generate_preset = None;
    let mut save_directory = None;
    let mut autosave_secs = 0u64;
    let mut join_attack_charge = 0u8;
    let mut storage_chest = None;
    let mut furnace = None;
    let mut crafting = false;
    let mut convert = false;
    let mut import_bounds = None;
    let mut explicit_spawn = false;
    let mut items = smolmc_sessions::gameplay::ItemConfig::default();
    let mut pvp = smolmc_sessions::gameplay::Config::default();
    let mut bridge_dir = None;
    let mut bridge_access = smolmc_bridge::Access::Observe;
    let mut bridge_fork_allow: Option<u32> = None;
    let mut world_profile = smolmc_sessions::WorldProfile::default();
    let mut ops_file = None;
    let mut op_level = None;
    let mut default_mode = None;
    let mut console = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--crafting" => crafting = true,
            "--inventory-policy" => {
                items.policy = match args.next().as_deref() {
                    Some("arena-kit") => smolmc_sessions::gameplay::InventoryPolicy::ArenaKit,
                    Some("items-keep") => smolmc_sessions::gameplay::InventoryPolicy::ItemsKeep,
                    Some("items-clear") => smolmc_sessions::gameplay::InventoryPolicy::ItemsClear,
                    _ => {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "--inventory-policy needs arena-kit, items-keep or items-clear",
                        ));
                    }
                };
            }
            "--max-items-per-world" | "--max-items-shared" => {
                let n = args
                    .next()
                    .and_then(|n| n.parse::<usize>().ok())
                    .ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "item budget needs positive integer",
                        )
                    })?;
                if arg == "--max-items-per-world" {
                    items.per_world = n;
                } else {
                    items.shared = n;
                }
            }
            "--pvp" => {
                pvp.enabled = match args.next().as_deref() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "--pvp needs on or off",
                        ));
                    }
                };
            }
            "--import-remove-unsupported" => convert = true,
            "--import-world" => {
                import_path = Some(std::path::PathBuf::from(args.next().ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "--import-world needs a world folder",
                    )
                })?));
            }
            "--generate" => {
                let raw = args.next().ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "--generate needs flat, void, or islands",
                    )
                })?;
                generate_preset =
                    Some(smolmc_sessions::BuiltinPreset::parse(&raw).ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "--generate needs flat, void, or islands",
                        )
                    })?);
            }
            "--autosave-secs" => {
                let secs: u64 = args
                    .next()
                    .and_then(|v| v.parse().ok())
                    .filter(|&v| v > 0 && v <= 86_400)
                    .ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "--autosave-secs needs 1..86400",
                        )
                    })?;
                autosave_secs = secs;
            }
            "--join-attack-charge" => {
                join_attack_charge = args
                    .next()
                    .and_then(|v| v.parse().ok())
                    .filter(|&v| v <= 20)
                    .ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "--join-attack-charge needs 0..20",
                        )
                    })?;
            }
            "--world-save" => {
                save_directory = Some(std::path::PathBuf::from(args.next().ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "--world-save needs a directory",
                    )
                })?));
            }
            "--storage-chest" | "--furnace" => {
                let text = args.next().ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidInput, format!("{arg} needs x,y,z"))
                })?;
                let values: Vec<i32> = text
                    .split(',')
                    .map(str::parse)
                    .collect::<Result<_, _>>()
                    .map_err(|_| {
                        io::Error::new(
                            io::ErrorKind::InvalidInput,
                            format!("invalid {arg} coordinates"),
                        )
                    })?;
                let position = Some(values.try_into().map_err(|_| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("{arg} needs three coordinates"),
                    )
                })?);
                if arg == "--storage-chest" {
                    storage_chest = position;
                } else {
                    furnace = position;
                }
            }
            "--import-bounds" => {
                let values = args.next().ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "--import-bounds needs minx,miny,minz,maxx,maxy,maxz",
                    )
                })?;
                let n = values
                    .split(',')
                    .map(str::parse::<i32>)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|_| {
                        io::Error::new(io::ErrorKind::InvalidInput, "invalid import bounds")
                    })?;
                if n.len() != 6 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "import bounds need six integers",
                    ));
                }
                import_bounds = Some(
                    smolmc_sessions::ImportBounds {
                        min: [n[0], n[1], n[2]],
                        max: [n[3], n[4], n[5]],
                    }
                    .validate()?,
                );
            }
            "--arena-spawn" => {
                explicit_spawn = true;
                let text = args.next().ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidInput, "--arena-spawn needs x,y,z")
                })?;
                let xyz: Vec<f64> = text
                    .split(',')
                    .map(str::parse)
                    .collect::<Result<_, _>>()
                    .map_err(|_| {
                        io::Error::new(io::ErrorKind::InvalidInput, "invalid arena spawn")
                    })?;
                pvp.spawn = xyz.try_into().map_err(|_| {
                    io::Error::new(io::ErrorKind::InvalidInput, "spawn needs three coordinates")
                })?;
            }
            "--bridge-dir" => {
                bridge_dir = Some(std::path::PathBuf::from(args.next().ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "--bridge-dir needs a new private directory path",
                    )
                })?));
            }
            "--bridge-access" => {
                bridge_access = match args.next().as_deref() {
                    Some("observe") => smolmc_bridge::Access::Observe,
                    Some("control") => smolmc_bridge::Access::Control,
                    _ => {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "--bridge-access needs observe or control",
                        ));
                    }
                };
            }
            "--bridge-allow-fork-caps" => {
                let raw = args.next().ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "--bridge-allow-fork-caps needs a hex u32 mask (e.g. 0x40000 for F10b)",
                    )
                })?;
                let hex = raw
                    .strip_prefix("0x")
                    .or_else(|| raw.strip_prefix("0X"))
                    .unwrap_or(&raw);
                bridge_fork_allow = Some(u32::from_str_radix(hex, 16).map_err(|_| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "--bridge-allow-fork-caps needs a hex u32 mask",
                    )
                })?);
            }
            "--properties" => {
                properties_path = std::path::PathBuf::from(args.next().ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidInput, "--properties needs a path")
                })?);
            }
            "--bind" => {
                bind = Some(
                    args.next()
                        .ok_or_else(|| {
                            io::Error::new(io::ErrorKind::InvalidInput, "--bind needs an IP:port")
                        })?
                        .parse()
                        .map_err(|_| {
                            io::Error::new(io::ErrorKind::InvalidInput, "invalid --bind IP:port")
                        })?,
                );
            }
            "--instances" => {
                instances = args
                    .next()
                    .and_then(|v| v.parse().ok())
                    .filter(|n| (1..=4096).contains(n))
                    .ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidInput, "--instances needs 1..4096")
                    })?;
            }
            "--world-profile" => {
                world_profile = match args.next().as_deref() {
                    Some("editable") => smolmc_sessions::WorldProfile::editable(),
                    Some("build") => smolmc_sessions::WorldProfile::builder(),
                    Some("read-only") => smolmc_sessions::WorldProfile::read_only(),
                    _ => {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "--world-profile needs editable, build or read-only",
                        ));
                    }
                };
            }
            "--trace-connections" => config.trace_connections = true,
            "--ops-file" => {
                ops_file = Some(std::path::PathBuf::from(args.next().ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidInput, "--ops-file needs a path")
                })?));
            }
            "--item-patch-capacity" => {
                // Distinct item component patches the process can hold
                // (`smolmc_sessions::set_item_patch_capacity`); set before any item
                // with components exists.
                let n: usize = args
                    .next()
                    .and_then(|v| v.parse().ok())
                    .filter(|v| (16..=65_535).contains(v))
                    .ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "--item-patch-capacity needs 16..65535",
                        )
                    })?;
                smolmc_sessions::set_item_patch_capacity(n);
            }
            "--op-permission-level" => {
                op_level = Some(
                    args.next()
                        .and_then(|v| v.parse::<u8>().ok())
                        .filter(|v| (1..=4).contains(v))
                        .ok_or_else(|| {
                            io::Error::new(
                                io::ErrorKind::InvalidInput,
                                "--op-permission-level needs 1..4",
                            )
                        })?,
                );
            }
            "--gamemode" => {
                default_mode = Some(
                    args.next()
                        .and_then(|v| {
                            smolmc_sessions::properties::GAME_MODES
                                .iter()
                                .position(|name| *name == v)
                        })
                        .map(|mode| mode as u8)
                        .ok_or_else(|| {
                            io::Error::new(
                                io::ErrorKind::InvalidInput,
                                "--gamemode needs survival, creative, adventure or spectator",
                            )
                        })?,
                );
            }
            "--console" => console = true,
            "--max-connections" | "--connection-rate" | "--per-ip-rate" => {
                let value: usize = args
                    .next()
                    .ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "resource option needs a positive integer",
                        )
                    })?
                    .parse()
                    .map_err(|_| {
                        io::Error::new(io::ErrorKind::InvalidInput, "invalid resource limit")
                    })?;
                if value == 0 || value > 10000 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "resource limit must be 1..10000",
                    ));
                }
                match arg.as_str() {
                    "--max-connections" => {
                        if value > 4096 {
                            return Err(io::Error::new(
                                io::ErrorKind::InvalidInput,
                                "max connections must be <=4096",
                            ));
                        }
                        config.max_connections = value;
                    }
                    "--connection-rate" => config.accepts_per_second = value,
                    _ => config.accepts_per_ip_per_second = value,
                }
            }
            "--help" | "-h" => {
                println!(
                    "smolmc [--inventory-policy arena-kit|items-keep|items-clear] [--max-items-per-world N] [--max-items-shared N] [--pvp on|off] [--join-attack-charge TICKS] [--arena-spawn X,Y,Z] [--import-world PATH --import-bounds MIN_X,MIN_Y,MIN_Z,MAX_X,MAX_Y,MAX_Z] [--import-remove-unsupported] [--generate flat|void|islands] [--world-save DIRECTORY] [--autosave-secs N] [--storage-chest X,Y,Z] [--furnace X,Y,Z] [--crafting] [--bridge-dir NEW_PATH] [--bridge-access observe|control] [--bridge-allow-fork-caps HEX] [--bind IP:PORT] [--instances N] [--world-profile build|editable|read-only] [--trace-connections] [--max-connections N] [--connection-rate N] [--per-ip-rate N] [--ops-file PATH] [--op-permission-level 1-4] [--gamemode survival|creative|adventure|spectator] [--console] [--properties PATH] [--item-patch-capacity N]\nMinecraft 26.3 protocol 777, online login, isolated arenas, optional PvP, bounded imported or generated terrain and build interactions. Optional Java control bridge.\n--bridge-allow-fork-caps is the startup operator allowlist for extension fork capabilities (hex u32 mask, bits 2..18; e.g. 0x40000 = F10b). Default 0: schema 1.7 identity peers never get a fork capability unless explicitly allowed here; base terrain/command capabilities are unaffected.\nJoins route round-robin across N isolated arenas (default 1). Imports are strict unless unsupported-state removal is explicitly enabled. Item drops/durability/armor require explicit items-keep or items-clear inventory policy. --join-attack-charge credits 0..20 attack-strength ticks before a player's first attack after joining or respawning (vanilla 0; 20 restores the pre-wave always-charged first hit).\n--generate builds a bounded built-in world (flat, void, or islands) without an external world folder. --world-save requires one editable imported or generated instance; restore at startup and send SIGUSR1 or pass --autosave-secs N for checkpoints (SMOLWS01–SMOLWS07). With --storage-chest, --furnace or --crafting + items policy, checkpoints include independent directional chests, furnaces (with burning block light), player inventories, survival health/food/effects/bed respawn and world daylight clock. --crafting enables survival crafting, smelting, farming, fluids, mobs, status effects and slash commands in build-profile worlds.\nVanilla 26.3 commands are permission-gated: --ops-file loads and maintains a vanilla ops.json (otherwise operators live in memory), --op-permission-level sets the level /op grants (default 4), --console runs stdin lines as server-console commands (e.g. `op NAME`).\nserver.properties (vanilla format, docs/SERVER_PROPERTIES.md) is read from the working directory or --properties PATH and saved back on start, like vanilla; command-line options override it (--gamemode overrides its gamemode, default survival; PvP arenas pass --gamemode adventure or set gamemode=adventure). An empty server-ip binds loopback.\nDefaults: loopback 127.0.0.1:25565, max-players 20, 512 connections, 256 accepts/s, 32 accepts/IP/s. Ctrl-C or SIGTERM stops all connections."
                );
                return Ok(());
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "unknown argument; use --help",
                ));
            }
        }
    }
    if generate_preset.is_some() && (import_path.is_some() || import_bounds.is_some()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "--generate cannot be combined with --import-world or --import-bounds",
        ));
    }
    if autosave_secs > 0 && save_directory.is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "--autosave-secs requires --world-save",
        ));
    }
    if save_directory.is_some()
        && ((import_path.is_none() && generate_preset.is_none()) || instances != 1)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "--world-save requires --import-world or --generate and exactly one instance",
        ));
    }
    for (option, enabled) in [
        ("--storage-chest", storage_chest.is_some()),
        ("--furnace", furnace.is_some()),
    ] {
        if enabled
            && (save_directory.is_none()
                || items.policy == smolmc_sessions::gameplay::InventoryPolicy::ArenaKit)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "{option} requires --world-save and --inventory-policy items-keep or items-clear"
                ),
            ));
        }
    }
    if crafting && world_profile != smolmc_sessions::WorldProfile::builder() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "--crafting requires --world-profile build",
        ));
    }
    // `Main`: `server.properties` is loaded before the world and saved back
    // once the service has applied it (`DedicatedServerSettings.forceSave`).
    let (properties, existed) =
        smolmc_sessions::properties::ServerProperties::load(&properties_path);
    let bind = match bind {
        Some(bind) => bind,
        None => {
            let ip = if properties.server_ip.is_empty() {
                "127.0.0.1"
            } else {
                properties.server_ip.as_str()
            };
            let port = u16::try_from(properties.server_port).map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidInput, "server-port must be 0..65535")
            })?;
            std::net::ToSocketAddrs::to_socket_addrs(&(ip, port))?
                .next()
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidInput, "server-ip does not resolve")
                })?
        }
    };
    let (mut service, store) = if let Some(path) = import_path {
        let bounds = import_bounds.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "--import-world requires explicit --import-bounds",
            )
        })?;
        let spawn = explicit_spawn.then_some(pvp.spawn);
        // The listener is not bound yet. Bounded import/serialization runs outside the reactor.
        tokio::task::spawn_blocking(move || {
            let mut service =
                Service::import_instances(instances, world_profile, &path, bounds, spawn, convert)?;
            service.configure_items(items)?;
            service.configure_crafting(crafting)?;
            let store = save_directory
                .map(|directory| {
                    WorldSave::open_with_containers(
                        &mut service,
                        &path,
                        &directory,
                        storage_chest,
                        furnace,
                    )
                })
                .transpose()?;
            Ok::<_, io::Error>((service, store))
        })
        .await
        .map_err(io::Error::other)??
    } else if let Some(preset) = generate_preset {
        let spawn = explicit_spawn.then_some(pvp.spawn);
        tokio::task::spawn_blocking(move || {
            let mut service = Service::generate_instances(instances, world_profile, preset, spawn)?;
            service.configure_items(items)?;
            service.configure_crafting(crafting)?;
            let store = save_directory
                .map(|directory| {
                    WorldSave::open_with_source(
                        &mut service,
                        None,
                        &directory,
                        storage_chest,
                        furnace,
                    )
                })
                .transpose()?;
            Ok::<_, io::Error>((service, store))
        })
        .await
        .map_err(io::Error::other)??
    } else {
        if import_bounds.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "--import-bounds requires --import-world",
            ));
        }
        let mut service = Service::with_profiled_instances(instances, world_profile)?;
        service.configure_items(items)?;
        service.configure_crafting(crafting)?;
        (service, None)
    };
    if !explicit_spawn {
        pvp.spawn = service.arena_spawn();
    }
    if bridge_dir.is_none() && bridge_access == smolmc_bridge::Access::Control {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "--bridge-access requires --bridge-dir",
        ));
    }
    if bridge_dir.is_none() && bridge_fork_allow.is_some() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "--bridge-allow-fork-caps requires --bridge-dir",
        ));
    }
    service.configure_pvp(pvp)?;
    service.configure_join_attack_charge(join_attack_charge);
    let not_honoured = properties.not_honoured().join(",");
    if !properties.online_mode {
        eprintln!(
            "server_properties warning=online-mode=false is not honoured: SmolMC always verifies accounts"
        );
    }
    eprintln!(
        "server_properties status=loaded path={} existed={existed} max_players={} not_honoured={not_honoured}",
        properties_path.display(),
        properties.max_players,
    );
    service.configure_properties(properties, Some(properties_path));
    if let Some(mode) = default_mode {
        service.set_default_game_mode(mode);
    }
    if let Some(level) = op_level {
        service.set_operator_level(level);
    }
    if let Some(path) = ops_file {
        service.load_operators(path)?;
    }
    let service = Arc::new(service);
    if console {
        // One opt-in, server-wide reader thread (stdin is blocking); each
        // line runs on the command core like `DedicatedServer.handleConsoleInputs`.
        let console = Arc::clone(&service);
        let runtime = tokio::runtime::Handle::current();
        std::thread::Builder::new()
            .name("smolmc-console".into())
            .spawn(move || {
                let _guard = runtime.enter();
                for line in std::io::BufRead::lines(std::io::stdin().lock()) {
                    let Ok(line) = line else { break };
                    let line = line.trim();
                    if !line.is_empty() && console.run_console(line).is_err() {
                        eprintln!("console: command rejected");
                    }
                }
            })?;
    }
    service.start_active_furnace_lighting();
    let listener = TcpListener::bind(bind).await?;
    let bridge = bridge_dir
        .as_ref()
        .map(|directory| {
            smolmc_bridge::Bridge::start_with_fork_allow(
                Arc::clone(&service),
                directory,
                bridge_access,
                bridge_fork_allow.unwrap_or(0),
            )
        })
        .transpose()?;
    let saves = if let Some((store, edits)) = store {
        let trigger =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::user_defined1())?;
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(operator_saves(
            Arc::clone(&service),
            Arc::new(store),
            trigger,
            autosave_secs,
            stopped,
        ));
        eprintln!(
            "world_save status=loaded edits={edits} operator_signal=SIGUSR1 autosave_secs={autosave_secs}"
        );
        Some((stop, task))
    } else {
        None
    };
    let metrics = Arc::new(Metrics::default());
    eprintln!(
        "ready address={} minecraft=26.3 protocol=777 stage=M4B-Items online=true max_players={} max_connections={} registry_bytes={} chunk_template_bytes={}",
        listener.local_addr()?,
        service.max_players(),
        config.max_connections,
        service.registry_bytes(),
        service.chunk_template_bytes()
    );
    let sessions = Arc::clone(&service);
    let result = serve_with(
        listener,
        config,
        Arc::clone(&metrics),
        {
            let service = Arc::clone(&service);
            async move {
                tokio::select! {
                    _ = shutdown_signal() => {},
                    _ = service.stop_requested() => {
                        // Let the disconnect packets reach the players.
                        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                    },
                }
            }
        },
        move |connection, context| {
            let sessions = Arc::clone(&sessions);
            async move { sessions.handle(connection, context).await }
        },
    )
    .await;
    let save_cleanup = if let Some((stop, task)) = saves {
        let _ = stop.send(());
        task.await.map_err(io::Error::other)
    } else {
        Ok(())
    };
    let bridge_cleanup = match bridge {
        Some(bridge) => bridge.shutdown().await,
        None => Ok(()),
    };
    let cleanup = service.shutdown().await;
    eprintln!("stopped metrics={:?}", metrics.snapshot());
    eprintln!("stopped sessions={:?}", service.metrics.snapshot());
    result.and(save_cleanup).and(bridge_cleanup).and(cleanup)
}
