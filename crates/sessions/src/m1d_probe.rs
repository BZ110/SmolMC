//! Private test-only post-authentication Play probes. Never compiled into the
//! production server, no auth mode/endpoint override and no session-service load.
mod bucket;
mod husbandry;

use super::*;
use smolmc_network::{Config, Metrics as NetworkMetrics, serve_with, transport::ByteBudget};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::oneshot,
    task::JoinHandle,
};

struct Server {
    address: std::net::SocketAddr,
    stop: oneshot::Sender<()>,
    task: JoinHandle<io::Result<()>>,
    service: Arc<Service>,
    network: Arc<NetworkMetrics>,
    worlds: Vec<WorldHandle>,
}
impl Server {
    async fn start() -> Self {
        Self::partitioned(1).await
    }
    async fn partitioned(count: usize) -> Self {
        Self::partitioned_mode(count, false).await
    }
    async fn partitioned_mode(count: usize, cloned: bool) -> Self {
        Self::configured(count, cloned, false).await
    }
    async fn configured(count: usize, cloned: bool, pvp: bool) -> Self {
        let service = Arc::new(Service::new().unwrap());
        // The M3 probes hit right after joining with the arena's accepted
        // always-charged first attack.
        service.configure_join_attack_charge(20);
        if pvp {
            service
                .configure_pvp(gameplay::Config {
                    enabled: true,
                    ..Default::default()
                })
                .unwrap();
        }
        Self::serve_service(service, count, cloned).await
    }
    async fn serve_service(service: Arc<Service>, count: usize, cloned: bool) -> Self {
        service.start_active_furnace_lighting();
        let mut worlds = vec![service.default_world().unwrap()];
        if cloned && service.imported_terrain().is_none() {
            service
                .edit_world(worlds[0], [8, 62, 8], Material::Air)
                .unwrap();
        }
        for _ in 1..count {
            worlds.push(if cloned {
                service.clone_world(worlds[0]).unwrap()
            } else {
                service.create_world().unwrap()
            });
        }
        let account_pool = std::env::var("SMOLMC_PROBE_ACCOUNT_POOL")
            .ok()
            .map(|value| {
                let limit: i32 = value.parse().unwrap();
                assert!((4..=1024).contains(&limit));
                limit
            });
        let routes = Arc::new(worlds.clone());
        let network = Arc::new(NetworkMetrics::default());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, done) = oneshot::channel();
        let sessions = Arc::clone(&service);
        let metrics = Arc::clone(&network);
        let next = Arc::new(AtomicI32::new(1));
        let task = tokio::spawn(serve_with(
            listener,
            Config {
                max_connections: 512,
                accepts_per_second: 10000,
                accepts_per_ip_per_second: 10000,
                ..Config::default()
            },
            metrics,
            async {
                let _ = done.await;
            },
            move |mut connection, context| {
                let service = Arc::clone(&sessions);
                let id = next.fetch_add(1, Relaxed);
                let world = routes[(id as usize - 1) % routes.len()].id;
                async move {
                    // Synthetic identities are internal fixtures only. This path is
                    // absent from the actual executable; it measures Play, not auth.
                    let account = account_pool.map_or(id, |pool| (id - 1) % pool + 1);
                    let mut uuid = [0; 16];
                    uuid[..4].copy_from_slice(&account.to_be_bytes());
                    let profile = Arc::new(login::Profile {
                        uuid,
                        name: format!("Probe{account}"),
                        properties: Vec::new(),
                    });
                    connection.enable_encryption(&[7; 16])?;
                    connection.enable_compression(256)?;
                    connection.inbound.set_limit(CONTROL_LIMIT)?;
                    if account_pool.is_some() {
                        // Reconnects reuse the UUID and still receive a new entity ID.
                        connection
                            .outbound
                            .send(&login::play_login(id, service.registries.dimension_id, 512))
                            .await?;
                    }
                    {
                        let result = service
                            .play(&mut connection, &context, id, profile, world)
                            .await;
                        if let Err(error) = &result {
                            eprintln!("probe_entity={id} kind={:?} reason={error}", error.kind());
                        }
                        result
                    }
                }
            },
        ));
        Self {
            address,
            stop,
            task,
            service,
            network,
            worlds,
        }
    }
    async fn stop(self) -> (Snapshot, smolmc_network::Snapshot) {
        self.stop.send(()).unwrap();
        self.task.await.unwrap().unwrap();
        self.service.shutdown().await.unwrap();
        if let Ok(path) = std::env::var("SMOLMC_ITEMS_TIMING") {
            std::fs::write(path, format!("{:#}\n", crate::perf::snapshot())).unwrap();
        }
        (self.service.metrics.snapshot(), self.network.snapshot())
    }
}
#[derive(Default, Debug)]
struct Stats {
    chunks: usize,
    spawns: usize,
    removes: usize,
    positions: usize,
    poses: usize,
    crouches: usize,
    chats: usize,
    keepalives: usize,
    server_closed: bool,
}
#[derive(Default, Clone, Debug)]
struct Observation {
    self_entity: i32,
    /// Last permission level from EntityEvent 24..=28.
    permission: Option<u8>,
    commands: Vec<String>,
    command_trees: usize,
    entities: HashMap<i32, [u8; 16]>,
    blocks: HashMap<[i32; 3], i32>,
    chats: Vec<String>,
    system_messages: Vec<String>,
    health: Option<f32>,
    food: Option<i32>,
    saturation: Option<f32>,
    day_time: Option<i64>,
    finish_uses: usize,
    mob_effects: HashMap<i32, (i32, i32)>,
    absorption: f32,
    movement_speed: Option<f64>,
    cooldowns: Vec<(String, i32)>,
    explosions: Vec<([f64; 3], i32, bool)>,
    sim_entities: HashMap<i32, i32>,
    sim_spawns: Vec<i32>,
    living_flags: HashMap<i32, u8>,
    aggressive_mobs: HashSet<i32>,
    entity_health: HashMap<i32, f32>,
    sheep_coats: HashMap<i32, u8>,
    tnt_fuses: HashMap<i32, i32>,
    swings: usize,
    smoke: usize,
    death_animations: Vec<i32>,
    hurts: usize,
    deaths: usize,
    respawns: usize,
    velocities: usize,
    last_velocity: [f64; 3],
    inventory: Vec<i32>,
    stacks: Vec<wire::pvp::Item>,
    revision: i32,
    cursor: wire::pvp::Item,
    menu: Option<i32>,
    menu_type: i32,
    menu_stacks: Vec<wire::pvp::Item>,
    menu_cursor: wire::pvp::Item,
    menu_revision: i32,
    menu_properties: [i16; 4],
    mining_hits: Vec<([i32; 3], i32, bool)>,
    recipe_count: Option<i32>,
    recipe_ghost_window: Option<i32>,
    chest_lids: Vec<bool>,
    chest_lid_events: Vec<([i32; 3], bool)>,
    items: HashMap<i32, wire::pvp::Item>,
    item_positions: HashMap<i32, [f64; 3]>,
    pickups: usize,
    armor: HashMap<i32, [i32; 4]>,
    equipped: HashMap<i32, [i32; 2]>,
    sounds: HashMap<String, usize>,
    sweeps: usize,
    crits: usize,
    wake_ups: usize,
    sleeping_poses: Vec<i32>,
    chunks: usize,
    unloads: usize,
    teleports: usize,
    position: [f64; 3],
    block_acks: Vec<i32>,
    light_updates: usize,
    light_bytes_received: usize,
    block_light_sections: HashMap<(ChunkPos, i32), [u8; 2048]>,
    titles: Vec<String>,
    subtitles: Vec<String>,
    actionbars: Vec<String>,
    scoreboard_title: Option<String>,
    /// Objectives the client holds: vanilla `/scoreboard` objectives and
    /// the bridge sidebar coexist, each with its own add/change/remove
    /// lifecycle.
    scoreboard_objectives: std::collections::HashSet<String>,
    scoreboard_scores: Vec<(String, i32)>,
    bossbars: Vec<([u8; 16], i32)>,
    gamemode: Option<u8>,
    game_events: Vec<(u8, f32)>,
    abilities_flags: Option<u8>,
}
impl Observation {
    fn block_light_at(&self, pos: [i32; 3]) -> u8 {
        let key = (
            ChunkPos {
                x: pos[0].div_euclid(16),
                z: pos[2].div_euclid(16),
            },
            pos[1].div_euclid(16),
        );
        let Some(data) = self.block_light_sections.get(&key) else {
            return 0;
        };
        let i = (pos[1].rem_euclid(16) * 256 + pos[2].rem_euclid(16) * 16 + pos[0].rem_euclid(16))
            as usize;
        (data[i / 2] >> ((i % 2) * 4)) & 15
    }
}
struct Client {
    observation: Arc<Mutex<Observation>>,
    stop: oneshot::Sender<()>,
    task: JoinHandle<io::Result<Stats>>,
    commands: tokio::sync::mpsc::Sender<Vec<Vec<u8>>>,
}
impl Client {
    async fn start(address: std::net::SocketAddr, chat: bool, spoof: bool) -> Self {
        Self::start_mode(address, chat, spoof, true).await
    }
    async fn stationary(address: std::net::SocketAddr) -> Self {
        Self::start_mode(address, false, false, false).await
    }
    async fn start_mode(
        address: std::net::SocketAddr,
        chat: bool,
        spoof: bool,
        moving: bool,
    ) -> Self {
        let budget = ByteBudget::new(1024 * 1024);
        let mut connection = Connection::new(TcpStream::connect(address).await.unwrap(), budget);
        connection.inbound.receive_server_packets().unwrap();
        connection.inbound.set_work_limit(8 * 1024 * 1024).unwrap();
        connection.enable_encryption(&[7; 16]).unwrap();
        connection.enable_compression(256).unwrap();
        let (stop, done) = oneshot::channel();
        let (ready, loaded) = oneshot::channel();
        let observation = Arc::new(Mutex::new(Observation::default()));
        let (commands, ingress) = tokio::sync::mpsc::channel(8);
        let task = tokio::spawn(pump(
            connection,
            done,
            ready,
            (chat, spoof, moving),
            Arc::clone(&observation),
            ingress,
        ));
        timeout(Duration::from_secs(20), loaded)
            .await
            .unwrap()
            .unwrap();
        Self {
            stop,
            task,
            observation,
            commands,
        }
    }
    async fn send(&self, packet: Vec<u8>) {
        self.commands.send(vec![packet]).await.unwrap();
    }
    async fn sequence(&self, packets: Vec<Vec<u8>>) {
        self.commands.send(packets).await.unwrap();
    }
    fn observe(&self) -> Observation {
        self.observation.lock().unwrap().clone()
    }
    async fn wait(&self, predicate: impl Fn(&Observation) -> bool) {
        timeout(Duration::from_secs(5), async {
            while !predicate(&self.observe()) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("observation predicate timed out: {:?}", self.observe()));
    }
    async fn stop(self) -> Stats {
        let _ = self.stop.send(());
        self.task.await.unwrap().unwrap()
    }
}
async fn pump(
    mut connection: Connection,
    mut done: oneshot::Receiver<()>,
    ready: oneshot::Sender<()>,
    modes: (bool, bool, bool),
    observation: Arc<Mutex<Observation>>,
    mut commands: tokio::sync::mpsc::Receiver<Vec<Vec<u8>>>,
) -> io::Result<Stats> {
    let (chat, spoof, moving) = modes;
    let mut ready = Some(ready);
    let mut stats = Stats::default();
    let mut info = HashSet::new();
    let mut self_id = None;
    let mut initializing = 0u32;
    let mut entities = HashMap::new();
    let mut ticks = 0u64;
    let mut pvp_mode = false;
    let combat = std::env::var("SMOLMC_PROBE_COMBAT").as_deref() == Ok("1");
    let imported = std::env::var_os("SMOLMC_PROBE_IMPORT").is_some();
    let mut command_sent = false;
    let mut interval = tokio::time::interval(Duration::from_millis(50));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        let packet = tokio::select! {
            _=&mut done=>return Ok(stats),
            Some(packets)=commands.recv()=>{connection.outbound.send_batch(&packets).await?;continue;},
            _=interval.tick(),if ready.is_none()=>{
                if !moving {continue;}
                ticks+=1;
                let t=ticks as f64*0.05;
                let mut e=login::Encoder::new(0x1f);
                for v in [8.+2.*t.sin(),if imported {if combat{200.}else{201.}} else if combat {64.} else {65.},(if imported{-40.}else{8.})+2.*t.cos()] {e.raw(&v.to_be_bytes());}
                for v in [((ticks*3)%360) as f32,0.] {e.raw(&v.to_be_bytes());}e.byte(0);
                connection.outbound.send(&e.finish()).await?;
                if ticks.is_multiple_of(20) {connection.outbound.send(&[0x2b,if ticks.is_multiple_of(40) {0}else{32}]).await?;}
                if chat && ticks%40==20 {
                    let mut e=login::Encoder::new(9);e.string("probe hello");e.raw(&[0;16]);e.boolean(false);e.varint(0);e.raw(&[0;3]);e.byte(1);
                    connection.outbound.send(&e.finish()).await?;
                }
                if combat && ticks.is_multiple_of(13)&&let Some(&target)=entities.keys().min(){let mut attack=login::Encoder::new(1);attack.varint(target);connection.outbound.send(&attack.finish()).await?;}
                if spoof && ticks==2 {connection.outbound.send(&[0x2a,0xff,0xff,0xff,0xff,7,1,0]).await?;}
                continue;
            },
            packet=connection.inbound.read_packet()=>match packet {
                Ok(p)=>p,
                Err(e) if matches!(e.kind(),io::ErrorKind::UnexpectedEof|io::ErrorKind::ConnectionReset)=>{stats.server_closed=true;return Ok(stats);},
                Err(e)=>return Err(e),
            }
        };
        let mut r = Reader::new(&packet);
        let id = r.varint().map_err(malformed)?;
        match id {
            0x10 => {
                // Independent bounded decoder for the vanilla 26.3
                // ClientboundCommandsPacket (flags, children, redirect,
                // name, argument type id + properties, suggestions); it
                // records the root literal names.
                let n = r.varint().unwrap();
                assert!((1..=4096).contains(&n));
                let mut kinds = Vec::with_capacity(n as usize);
                let mut labels = Vec::with_capacity(n as usize);
                let mut child_lists = Vec::with_capacity(n as usize);
                for _ in 0..n {
                    let flags = r.byte().unwrap();
                    assert_eq!(flags & !0x3f, 0, "unknown command node flags");
                    let children = r.varint().unwrap();
                    assert!((0..=n).contains(&children));
                    let mut list = Vec::new();
                    for _ in 0..children {
                        let child = r.varint().unwrap();
                        assert!((0..n).contains(&child));
                        list.push(child as usize);
                    }
                    if flags & 8 != 0 {
                        let redirect = r.varint().unwrap();
                        assert!((0..n).contains(&redirect));
                    }
                    let mut label = String::new();
                    match flags & 3 {
                        0 => {}
                        1 => label = r.string(256).unwrap().to_owned(),
                        2 => {
                            label = r.string(256).unwrap().to_owned();
                            // command_argument_type ids with properties
                            // (ArgumentTypeInfos registration order).
                            match r.varint().unwrap() {
                                id @ 1..=4 => {
                                    // float, double, integer, long bounds.
                                    let width = [4, 8, 4, 8][id as usize - 1];
                                    let bounds = r.byte().unwrap();
                                    assert_eq!(bounds & !3, 0);
                                    let present =
                                        usize::from(bounds & 1) + usize::from(bounds >> 1);
                                    r.take(width * present).unwrap();
                                }
                                5 => assert!((0..=2).contains(&r.varint().unwrap())),
                                6 | 31 => {
                                    r.byte().unwrap();
                                }
                                43 => {
                                    r.take(4).unwrap();
                                }
                                44..=48 => {
                                    r.string(256).unwrap();
                                }
                                0..=61 => {}
                                other => panic!("unknown argument type {other}"),
                            }
                            if flags & 16 != 0 {
                                r.string(256).unwrap();
                            }
                        }
                        _ => panic!("invalid command node type"),
                    }
                    kinds.push(flags & 3);
                    labels.push(label);
                    child_lists.push(list);
                }
                let root = r.varint().unwrap();
                assert!((0..n).contains(&root) && kinds[root as usize] == 0);
                r.finish().unwrap();
                let names: Vec<String> = child_lists[root as usize]
                    .iter()
                    .filter(|&&c| kinds[c] == 1)
                    .map(|&c| labels[c].clone())
                    .collect();
                if names.iter().any(|name| name == "arena") && !command_sent {
                    command_sent = true;
                    let mut command = login::Encoder::new(7);
                    command.string("arena b");
                    connection.outbound.send(&command.finish()).await?;
                }
                let mut observation = observation.lock().unwrap();
                observation.commands = names;
                observation.command_trees += 1;
            }
            0x32 => {
                let id = i32::from_be_bytes(r.take(4).unwrap().try_into().unwrap());
                assert!(id > 0 && self_id.is_none());
                self_id = Some(id);
                observation.lock().unwrap().self_entity = id;
            }
            0x49 => {
                let teleport_id = r.varint().unwrap();
                observation.lock().unwrap().teleports += 1;
                let position = r.take(24).unwrap();
                observation.lock().unwrap().position = std::array::from_fn(|i| {
                    f64::from_be_bytes(position[i * 8..i * 8 + 8].try_into().unwrap())
                });
                r.take(24).unwrap();
                let rotation = r.take(8).unwrap();
                // Absolute, or `/teleport` keeping rotation (relative
                // Y_ROT|X_ROT with zero deltas, acknowledged as-is here).
                let flags = r.take(4).unwrap();
                assert!(flags == [0; 4] || flags == [0, 0, 0, 24]);
                r.finish().unwrap();
                let mut ack = vec![0];
                wire::encode_varint(teleport_id, &mut ack);
                ack.extend_from_slice(position);
                ack.extend_from_slice(rotation);
                connection.outbound.send(&ack).await?;
                connection.outbound.send(&[0x2c]).await?;
            }
            0x2e => {
                assert!(packet.len() > 1000 && packet.len() < 256 * 1024);
                stats.chunks += 1;
                observation.lock().unwrap().chunks += 1;
            }
            0x08 => {
                let pos = play::unpack_block_pos(u64::from_be_bytes(
                    r.take(8).unwrap().try_into().unwrap(),
                ));
                let state = r.varint().unwrap();
                r.finish().unwrap();
                observation.lock().unwrap().blocks.insert(pos, state);
            }
            0x07 => {
                let pos = play::unpack_block_pos(u64::from_be_bytes(
                    r.take(8).unwrap().try_into().unwrap(),
                ));
                assert_eq!(r.byte().unwrap(), 1);
                let open = r.boolean().unwrap();
                assert_eq!(r.varint().unwrap(), 245);
                r.finish().unwrap();
                let mut o = observation.lock().unwrap();
                o.chest_lids.push(open);
                o.chest_lid_events.push((pos, open));
            }
            0x26 => {
                let z = i32::from_be_bytes(r.take(4).unwrap().try_into().unwrap());
                let x = i32::from_be_bytes(r.take(4).unwrap().try_into().unwrap());
                r.finish().unwrap();
                let mut o = observation.lock().unwrap();
                o.unloads += 1;
                o.blocks
                    .retain(|p, _| p[0].div_euclid(16) != x || p[2].div_euclid(16) != z);
                o.block_light_sections
                    .retain(|(c, _), _| c.x != x || c.z != z);
            }
            0x0b => {
                let limit = if stats.chunks <= 9 { 9 } else { 4 };
                assert!((1..=limit).contains(&r.varint().unwrap()));
                r.finish().unwrap();
                let mut ack = vec![0x0b];
                ack.extend_from_slice(&4f32.to_be_bytes());
                connection.outbound.send(&ack).await?;
                if stats.chunks >= 49
                    && let Some(ready) = ready.take()
                {
                    let _ = ready.send(());
                    if !pvp_mode {
                        connection.outbound.send(&[0x28, 2]).await?;
                    }
                }
            }
            0x2d => {
                let mut ack = vec![0x1c];
                ack.extend_from_slice(r.take(8).unwrap());
                r.finish().unwrap();
                connection.outbound.send(&ack).await?;
                stats.keepalives += 1;
            }
            0x47 => {
                // `ClientboundPlayerInfoUpdatePacket`: action set, entries.
                let actions = r.byte().unwrap();
                let count = r.varint().unwrap();
                // A joiner gets the roster of the others, then its own entry.
                if actions == 0xff {
                    initializing += 1;
                }
                for _ in 0..count {
                    let uuid: [u8; 16] = r.take(16).unwrap().try_into().unwrap();
                    if initializing == 2 && self_id.is_none() {
                        self_id = Some(i32::from_be_bytes(uuid[..4].try_into().unwrap()));
                        observation.lock().unwrap().self_entity = self_id.unwrap();
                    }
                    if actions & 0x01 != 0 {
                        r.string(16).unwrap();
                        let properties = r.varint().unwrap();
                        assert!(properties <= 16);
                        for _ in 0..properties {
                            r.string(64).unwrap();
                            r.string(32767).unwrap();
                            if r.boolean().unwrap() {
                                r.string(1024).unwrap();
                            }
                        }
                        info.insert(uuid);
                    } else {
                        assert!(info.contains(&uuid));
                    }
                    if actions & 0x02 != 0 {
                        assert!(!r.boolean().unwrap());
                    }
                    if actions & 0x04 != 0 {
                        assert!((0..=3).contains(&r.varint().unwrap()));
                    }
                    if actions & 0x08 != 0 {
                        assert!(r.boolean().unwrap());
                    }
                    if actions & 0x10 != 0 {
                        assert!(r.varint().unwrap() >= 0);
                    }
                    if actions & 0x20 != 0 {
                        assert!(!r.boolean().unwrap());
                    }
                    if actions & 0x40 != 0 {
                        r.varint().unwrap();
                    }
                    if actions & 0x80 != 0 {
                        r.boolean().unwrap();
                    }
                }
                r.finish().unwrap();
            }
            0x58 => {
                // ServerData: MOTD component, no icon.
                r.take(r.remaining().len() - 1).unwrap();
                assert!(!r.boolean().unwrap());
            }
            0x42 => {
                // Unsigned PlayerChat: index, sender, link index, no
                // signature, then the content.
                r.varint().unwrap();
                let sender: [u8; 16] = r.take(16).unwrap().try_into().unwrap();
                assert_eq!(r.varint().unwrap(), 0);
                assert!(!r.boolean().unwrap());
                let content = r.string(256).unwrap().to_owned();
                let account = i32::from_be_bytes(sender[..4].try_into().unwrap());
                stats.chats += 1;
                observation
                    .lock()
                    .unwrap()
                    .chats
                    .push(format!("<Probe{account}> {content}"));
            }
            0x01 => {
                let entity = r.varint().unwrap();
                let uuid: [u8; 16] = r.take(16).unwrap().try_into().unwrap();
                let kind = r.varint().unwrap();
                if kind == wire::items::ITEM_ENTITY {
                    let pos: [f64; 3] = std::array::from_fn(|_| {
                        f64::from_be_bytes(r.take(8).unwrap().try_into().unwrap())
                    });
                    wire::pvp::read_lp(&mut r).unwrap();
                    r.take(3).unwrap();
                    assert_eq!(r.varint().unwrap(), 0);
                    r.finish().unwrap();
                    let mut o = observation.lock().unwrap();
                    o.items.insert(entity, wire::pvp::Item::Empty);
                    o.item_positions.insert(entity, pos);
                    continue;
                }
                if [
                    wire::pvp::ENTITY_ARROW,
                    wire::pvp::ENTITY_FALLING_BLOCK,
                    wire::pvp::ENTITY_TNT,
                    wire::pvp::ENTITY_ENDER_PEARL,
                    wire::pvp::ENTITY_SNOWBALL,
                    wire::pvp::ENTITY_EGG,
                    wire::pvp::ENTITY_SPLASH_POTION,
                    wire::pvp::ENTITY_SMALL_FIREBALL,
                    wire::pvp::ENTITY_FISHING_BOBBER,
                    wire::pvp::ENTITY_COW,
                    wire::pvp::ENTITY_PIG,
                    wire::pvp::ENTITY_SHEEP,
                    wire::pvp::ENTITY_ZOMBIE,
                    wire::pvp::ENTITY_SKELETON,
                    wire::pvp::ENTITY_CREEPER,
                ]
                .contains(&kind)
                {
                    let pos: [f64; 3] = std::array::from_fn(|_| {
                        f64::from_be_bytes(r.take(8).unwrap().try_into().unwrap())
                    });
                    wire::pvp::read_lp(&mut r).unwrap();
                    r.take(3).unwrap();
                    r.varint().unwrap();
                    r.finish().unwrap();
                    let mut o = observation.lock().unwrap();
                    o.sim_entities.insert(entity, kind);
                    o.sim_spawns.push(kind);
                    let _ = pos;
                    continue;
                }
                if kind == wire::pvp::ENTITY_EXPERIENCE_ORB {
                    // Mending-era XP orbs (s75 `f02bf67`) drop on mob
                    // death: transient pickup targets, never PlayerInfo
                    // members (orb wire contract is vl-suite territory).
                    continue;
                }
                assert!(info.contains(&uuid));
                assert_eq!(kind, 159);
                r.take(24).unwrap();
                assert_eq!(r.byte().unwrap(), 0);
                r.take(3).unwrap();
                assert_eq!(r.varint().unwrap(), 0);
                r.finish().unwrap();
                assert!(entities.insert(entity, uuid).is_none());
                stats.spawns += 1;
            }
            0x23 => {
                let entity = r.varint().unwrap();
                assert_eq!(r.varint().unwrap(), 0);
                let pos = std::array::from_fn(|_| {
                    f64::from_be_bytes(r.take(8).unwrap().try_into().unwrap())
                });
                r.take(8).unwrap();
                if observation.lock().unwrap().items.contains_key(&entity) {
                    observation
                        .lock()
                        .unwrap()
                        .item_positions
                        .insert(entity, pos);
                } else {
                    assert!(
                        entities.contains_key(&entity)
                            || observation
                                .lock()
                                .unwrap()
                                .sim_entities
                                .contains_key(&entity)
                    );
                }
                r.boolean().unwrap();
                r.finish().unwrap();
                stats.positions += 1;
            }
            // `ClientboundMoveEntityPacket` Pos / PosRot (linear or stepped
            // delta) and Rot.
            0x36 | 0x37 | 0x39 => {
                let entity = r.varint().unwrap();
                assert!(
                    entities.contains_key(&entity)
                        || observation
                            .lock()
                            .unwrap()
                            .sim_entities
                            .contains_key(&entity)
                );
                if id == 0x39 {
                    r.take(3).unwrap();
                } else {
                    let steps = r.varint().unwrap() as u32 >> 1;
                    if steps == 0 {
                        r.take(6).unwrap();
                    }
                    for _ in 0..steps {
                        r.varint().unwrap();
                        r.take(6).unwrap();
                    }
                    if id == 0x37 {
                        r.take(2).unwrap();
                    }
                }
                r.finish().unwrap();
                stats.positions += 1;
            }
            0x55 => {
                let ent = r.varint().unwrap();
                assert!(
                    entities.contains_key(&ent)
                        || observation.lock().unwrap().sim_entities.contains_key(&ent)
                );
                r.byte().unwrap();
                r.finish().unwrap();
            }
            0x65 => {
                let entity = r.varint().unwrap();
                let first = r.byte().unwrap();
                if first == 8 {
                    let ser = r.varint().unwrap();
                    if ser == wire::items::ITEM_SERIALIZER {
                        let item = probe_item(&mut r);
                        assert_eq!(r.byte().unwrap(), 255);
                        r.finish().unwrap();
                        let mut o = observation.lock().unwrap();
                        if let std::collections::hash_map::Entry::Occupied(mut e) =
                            o.items.entry(entity)
                        {
                            e.insert(item);
                        } else {
                            assert!(o.sim_entities.contains_key(&entity));
                        }
                    } else if ser == 0 {
                        let flags = r.byte().unwrap();
                        assert_eq!(r.byte().unwrap(), 255);
                        r.finish().unwrap();
                        observation
                            .lock()
                            .unwrap()
                            .living_flags
                            .insert(entity, flags);
                    } else if ser == 1 {
                        let fuse = r.varint().unwrap();
                        assert_eq!(r.byte().unwrap(), 255);
                        r.finish().unwrap();
                        observation.lock().unwrap().tnt_fuses.insert(entity, fuse);
                    } else {
                        panic!("unexpected 0x65 field 8 serializer {ser}");
                    }
                    continue;
                }
                // Wave 2: `LivingEntity.DATA_EFFECT_PARTICLES` (10, particle
                // list) and `DATA_EFFECT_AMBIENCE_ID` (11, boolean).
                if first == 10 {
                    let ser = r.varint().unwrap();
                    if ser == 17 {
                        for _ in 0..r.varint().unwrap() {
                            assert_eq!(r.varint().unwrap(), 28);
                            r.take(4).unwrap();
                        }
                        assert_eq!(r.byte().unwrap(), 11);
                        assert_eq!(r.varint().unwrap(), 8);
                        r.boolean().unwrap();
                        assert_eq!(r.byte().unwrap(), 255);
                        r.finish().unwrap();
                    } else {
                        // `AbstractArrow.IN_GROUND` (index 10, BOOLEAN).
                        assert_eq!(ser, 8);
                        r.boolean().unwrap();
                        assert_eq!(r.byte().unwrap(), 255);
                        r.finish().unwrap();
                    }
                    continue;
                }
                if first == 9 {
                    assert_eq!(r.varint().unwrap(), 3);
                    let health = f32::from_be_bytes(r.take(4).unwrap().try_into().unwrap());
                    assert!((0.0..=20.).contains(&health));
                    assert_eq!(r.byte().unwrap(), 255);
                    r.finish().unwrap();
                    observation
                        .lock()
                        .unwrap()
                        .entity_health
                        .insert(entity, health);
                    continue;
                }
                if first == 1 {
                    assert_eq!(r.varint().unwrap(), 1);
                    let _air = r.varint().unwrap();
                    assert_eq!(r.byte().unwrap(), 255);
                    r.finish().unwrap();
                    continue;
                }
                if first == 18 {
                    let mut observed = observation.lock().unwrap();
                    assert_eq!(
                        observed.sim_entities.get(&entity),
                        Some(&wire::pvp::ENTITY_SHEEP)
                    );
                    assert_eq!(r.varint().unwrap(), 0);
                    let coat = r.byte().unwrap();
                    assert_eq!(coat & !31, 0);
                    assert_eq!(r.byte().unwrap(), 255);
                    r.finish().unwrap();
                    observed.sheep_coats.insert(entity, coat);
                    continue;
                }
                if first == 15 {
                    assert_eq!(r.varint().unwrap(), 0);
                    let flags = r.byte().unwrap();
                    assert_eq!(r.byte().unwrap(), 255);
                    r.finish().unwrap();
                    let mut o = observation.lock().unwrap();
                    assert!(o.sim_entities.contains_key(&entity));
                    if flags & 4 != 0 {
                        o.aggressive_mobs.insert(entity);
                    } else {
                        o.aggressive_mobs.remove(&entity);
                    }
                    continue;
                }
                if first == 16 || first == 17 {
                    let mut idx = first;
                    loop {
                        let ser = r.varint().unwrap();
                        match ser {
                            1 => {
                                let _ = r.varint().unwrap();
                            }
                            3 => {
                                let v = f32::from_be_bytes(r.take(4).unwrap().try_into().unwrap());
                                if idx == 17 && Some(entity) == self_id {
                                    observation.lock().unwrap().absorption = v;
                                }
                            }
                            8 => {
                                let _ = r.boolean().unwrap();
                            }
                            _ => panic!("unexpected 0x65 field {idx} serializer {ser}"),
                        }
                        let next = r.byte().unwrap();
                        if next == 255 {
                            break;
                        }
                        idx = next;
                    }
                    r.finish().unwrap();
                    continue;
                }
                assert!(
                    entities.contains_key(&entity)
                        || Some(entity) == self_id
                        || observation
                            .lock()
                            .unwrap()
                            .sim_entities
                            .contains_key(&entity)
                );
                if first == 6 {
                    // `LivingEntity.startSleeping` / `stopSleeping`: pose
                    // SLEEPING (2) or STANDING (0) plus `SLEEPING_POS_ID`.
                    assert_eq!(r.varint().unwrap(), 20);
                    let pose = r.varint().unwrap();
                    assert!(pose == 0 || pose == 2);
                    assert_eq!(r.byte().unwrap(), 14);
                    assert_eq!(r.varint().unwrap(), 11);
                    if r.boolean().unwrap() {
                        r.take(8).unwrap();
                    }
                    assert_eq!(r.byte().unwrap(), 255);
                    r.finish().unwrap();
                    observation.lock().unwrap().sleeping_poses.push(pose);
                    continue;
                }
                if first == 12 {
                    // `AbstractArrow.onHitEntity`: the victim's synced
                    // arrow count (`DATA_ARROW_COUNT`).
                    assert_eq!(r.varint().unwrap(), 1);
                    r.varint().unwrap();
                    assert_eq!(r.byte().unwrap(), 255);
                    r.finish().unwrap();
                    continue;
                }
                assert_eq!(first, 0);
                assert_eq!(r.varint().unwrap(), 0);
                let flags = r.byte().unwrap();
                observation
                    .lock()
                    .unwrap()
                    .living_flags
                    .insert(entity, flags);
                let next = r.byte().unwrap();
                if next == 255 {
                    r.finish().unwrap();
                    continue;
                }
                assert_eq!(next, 6);
                assert_eq!(r.varint().unwrap(), 20);
                let pose = r.varint().unwrap();
                assert!(pose == 0 || pose == 5);
                stats.crouches += usize::from(pose == 5);
                assert_eq!(r.byte().unwrap(), 255);
                r.finish().unwrap();
                stats.poses += 1;
            }
            0x4e => {
                assert_eq!(r.varint().unwrap(), 1);
                let entity = r.varint().unwrap();
                let mut o = observation.lock().unwrap();
                let item = o.items.remove(&entity).is_some();
                let sim = o.sim_entities.remove(&entity).is_some();
                o.item_positions.remove(&entity);
                drop(o);
                assert!(item || sim || entities.remove(&entity).is_some());
                r.finish().unwrap();
                stats.removes += 1;
            }
            0x46 => {
                assert_eq!(r.varint().unwrap(), 1);
                let uuid: [u8; 16] = r.take(16).unwrap().try_into().unwrap();
                assert!(info.remove(&uuid));
                r.finish().unwrap();
            }
            0x7c if r.remaining().first() == Some(&10) => {
                // Vanilla command feedback: a translatable compound (or the
                // red `sendFailure` wrapper around one). Records the key.
                r.byte().unwrap();
                let key = probe_translate_key(&mut r);
                // Overlays (`sendOverlayMessage`) are recorded the same way.
                let _overlay = r.boolean().unwrap();
                r.finish().unwrap();
                observation.lock().unwrap().system_messages.push(key);
            }
            0x7c => {
                assert_eq!(r.byte().unwrap(), 8);
                let len = u16::from_be_bytes(r.take(2).unwrap().try_into().unwrap());
                let text = r.take(len as usize).unwrap();
                assert!(text.starts_with(b"[System"));
                let mut observation = observation.lock().unwrap();
                if text.starts_with(b"[System relay]") {
                    stats.chats += 1;
                    observation
                        .chats
                        .push(String::from_utf8(text.to_vec()).unwrap());
                } else {
                    observation
                        .system_messages
                        .push(String::from_utf8(text.to_vec()).unwrap());
                }
                assert!(!r.boolean().unwrap());
                r.finish().unwrap();
            }
            0x6a => {
                pvp_mode = true;
                let health = f32::from_be_bytes(r.take(4).unwrap().try_into().unwrap());
                assert!((0.0..=20.).contains(&health));
                let food = r.varint().unwrap();
                assert!((0..=20).contains(&food));
                let sat = f32::from_be_bytes(r.take(4).unwrap().try_into().unwrap());
                assert!((0.0..=20.).contains(&sat));
                r.finish().unwrap();
                let mut o = observation.lock().unwrap();
                o.health = Some(health);
                o.food = Some(food);
                o.saturation = Some(sat);
            }
            0x12 => {
                let window = r.varint().unwrap();
                let revision = r.varint().unwrap();
                assert!(revision >= 0);
                let size = match (window, observation.lock().unwrap().menu_type) {
                    (0, _) | (_, 12) => 46,
                    (_, 5) => 90,
                    (_, 14) => 39,
                    _ => 63,
                };
                assert_eq!(r.varint().unwrap(), size);
                let stacks: Vec<_> = (0..size).map(|_| probe_item(&mut r)).collect();
                let cursor = probe_item(&mut r);
                r.finish().unwrap();
                let mut o = observation.lock().unwrap();
                if window == 0 {
                    o.inventory = stacks.iter().map(|i| i.id()).collect();
                    o.stacks = stacks;
                    o.revision = revision;
                    o.cursor = cursor;
                } else {
                    assert_eq!(o.menu, Some(window));
                    o.menu_stacks = stacks;
                    o.menu_cursor = cursor;
                    o.menu_revision = revision;
                }
            }
            0x3c => {
                let window = r.varint().unwrap();
                assert!(window > 0);
                let kind = r.varint().unwrap();
                let title: &[u8] = match kind {
                    2 => b"\x08\x00\x05Chest",
                    5 => b"\x08\x00\x0bLarge Chest",
                    12 => b"\x08\x00\x08Crafting",
                    14 => b"\x08\x00\x07Furnace",
                    _ => panic!("unexpected menu {kind}"),
                };
                assert_eq!(r.take(title.len()).unwrap(), title);
                r.finish().unwrap();
                let mut o = observation.lock().unwrap();
                o.menu = Some(window);
                o.menu_type = kind;
                o.menu_stacks.clear();
                o.menu_properties = [0; 4];
            }
            0x13 => {
                let window = r.varint().unwrap();
                let property = i16::from_be_bytes(r.take(2).unwrap().try_into().unwrap());
                let value = i16::from_be_bytes(r.take(2).unwrap().try_into().unwrap());
                r.finish().unwrap();
                let mut o = observation.lock().unwrap();
                assert_eq!(o.menu, Some(window));
                assert_eq!(o.menu_type, 14);
                o.menu_properties[property as usize] = value;
            }
            0x4b => observation.lock().unwrap().recipe_count = Some(r.varint().unwrap()),
            0x88 => {
                assert_eq!(r.varint().unwrap(), 1);
                assert_eq!(r.string(64).unwrap(), "minecraft:furnace_input");
                let count = r.varint().unwrap();
                assert!(count > 0);
                for _ in 0..count {
                    assert!(r.varint().unwrap() > 0);
                }
                assert_eq!(r.varint().unwrap(), 0);
                r.finish().unwrap();
            }
            0x40 => observation.lock().unwrap().recipe_ghost_window = Some(r.varint().unwrap()),
            0x2f => {
                let event = i32::from_be_bytes(r.take(4).unwrap().try_into().unwrap());
                let pos = play::unpack_block_pos(u64::from_be_bytes(
                    r.take(8).unwrap().try_into().unwrap(),
                ));
                let data = i32::from_be_bytes(r.take(4).unwrap().try_into().unwrap());
                assert!(!r.boolean().unwrap());
                r.finish().unwrap();
                match event {
                    2001 => assert!(Material::from_state(data).is_some_and(|m| !m.air())),
                    2019 | 2020 => {
                        observation
                            .lock()
                            .unwrap()
                            .mining_hits
                            .push((pos, data, event == 2020))
                    }
                    _ => panic!("unexpected level event {event}"),
                }
            }
            0x11 => {
                let window = r.varint().unwrap();
                r.finish().unwrap();
                let mut o = observation.lock().unwrap();
                if o.menu == Some(window) {
                    o.menu = None;
                    o.menu_stacks.clear();
                }
            }
            0x68 => {
                let id = r.varint().unwrap();
                assert!(
                    entities.contains_key(&id)
                        || Some(id) == self_id
                        || observation.lock().unwrap().sim_entities.contains_key(&id),
                    "equipment id={id} self={self_id:?}"
                );
                let mut items = [0; 6];
                loop {
                    let slot = r.byte().unwrap();
                    let index = (slot & 127) as usize;
                    assert!(index < 6);
                    items[index] = probe_stack(&mut r);
                    if slot & 128 == 0 {
                        break;
                    }
                }
                r.finish().unwrap();
                let mut o = observation.lock().unwrap();
                o.equipped.insert(id, [items[0], items[1]]);
                o.armor.insert(id, [items[2], items[3], items[4], items[5]]);
            }
            0x7f => {
                let id = r.varint().unwrap();
                {
                    let o = observation.lock().unwrap();
                    assert!(o.items.contains_key(&id) || o.sim_entities.contains_key(&id));
                }
                r.varint().unwrap();
                let n = r.varint().unwrap();
                assert!((1..=64).contains(&n));
                r.finish().unwrap();
                observation.lock().unwrap().pickups += n as usize;
            }
            0x7b => {
                let id = r.varint().unwrap();
                assert!(
                    entities.contains_key(&id)
                        || Some(id) == self_id
                        || observation.lock().unwrap().sim_entities.contains_key(&id)
                );
                assert!((0..=1).contains(&r.varint().unwrap()));
                assert_eq!(r.varint().unwrap(), 1);
                assert_eq!(r.varint().unwrap(), 6);
                r.finish().unwrap();
                observation.lock().unwrap().swings += 1;
            }
            0x19 => {
                r.varint().unwrap();
                r.varint().unwrap();
                r.varint().unwrap();
                r.varint().unwrap();
                assert!(!r.boolean().unwrap());
                r.finish().unwrap();
                observation.lock().unwrap().hurts += 1;
            }
            0x2b => {
                r.varint().unwrap();
                r.take(4).unwrap();
                r.finish().unwrap();
            }
            0x67 => {
                r.varint().unwrap();
                let v = wire::pvp::read_lp(&mut r).unwrap();
                assert!(v.iter().all(|v| v.is_finite() && v.abs() < 8.));
                r.finish().unwrap();
                let mut observed = observation.lock().unwrap();
                observed.velocities += 1;
                observed.last_velocity = v;
            }
            0x22 => {
                let entity = i32::from_be_bytes(r.take(4).unwrap().try_into().unwrap());
                let status = r.byte().unwrap();
                if (24..=28).contains(&status) {
                    // PlayerList.sendPlayerPermissionLevel for our player
                    // (sent before the probe learns its own entity id).
                    let _ = entity;
                    r.finish().unwrap();
                    observation.lock().unwrap().permission = Some(status - 24);
                    continue;
                }
                if status == 10 {
                    assert_eq!(
                        observation.lock().unwrap().sim_entities.get(&entity),
                        Some(&wire::pvp::ENTITY_SHEEP)
                    );
                    r.finish().unwrap();
                    continue;
                }
                // 3/9/31 legacy flow events; 60 = the `tickDeath` poof
                // (`LivingEntity.java:579-585`, s76 `87631c7`), broadcast
                // 20 ticks after the death event; 67 = drowning damage
                // (`LivingEntity.java:443-446`, survival S3 air sweep
                // `660216b`), broadcast when air supply hits -20.
                assert!(
                    matches!(status, 3 | 9 | 31 | 60 | 67),
                    "entity {entity} entity event {status}"
                );
                r.finish().unwrap();
                match status {
                    9 => observation.lock().unwrap().finish_uses += 1,
                    3 => observation.lock().unwrap().death_animations.push(entity),
                    // `FishingHook.retrieve`: the hooked entity is reeled in.
                    31 => {}
                    // The `tickDeath` poof carries no extra probe state.
                    60 => {}
                    // The drowning broadcast rides the air-supply sync; the
                    // probe only tracks the resulting health drop.
                    67 => {}
                    _ => unreachable!(),
                }
            }
            // Wave 2: `PlayerCombatEnd` (duration) and `PlayerCombatEnter`.
            0x43 => {
                r.varint().unwrap();
                r.finish().unwrap();
            }
            0x44 => {
                r.finish().unwrap();
            }
            0x45 => {
                r.varint().unwrap();
                // Wave 2: vanilla death messages are translatable
                // (compound) components; the empty message stays a string.
                match r.byte().unwrap() {
                    8 => {
                        let n = u16::from_be_bytes(r.take(2).unwrap().try_into().unwrap());
                        r.take(n as usize).unwrap();
                    }
                    10 => {
                        r.take(r.remaining().len()).unwrap();
                    }
                    tag => panic!("unexpected combat kill message tag {tag}"),
                }
                r.finish().unwrap();
                observation.lock().unwrap().deaths += 1;
                if combat {
                    connection.outbound.send(&[0xc, 0]).await?;
                }
            }
            0x54 => {
                r.varint().unwrap();
                r.string(64).unwrap();
                r.take(8).unwrap();
                assert!((0..=3).contains(&r.varint().unwrap()));
                // Optional previous game mode (0 absent, else id + 1).
                assert!((0..=4).contains(&r.varint().unwrap()));
                assert!(!r.boolean().unwrap());
                assert!(!r.boolean().unwrap());
                if r.boolean().unwrap() {
                    r.string(64).unwrap();
                    r.take(8).unwrap();
                }
                r.varint().unwrap();
                r.varint().unwrap();
                assert!((0..=3).contains(&r.byte().unwrap()));
                r.finish().unwrap();
                observation.lock().unwrap().respawns += 1;
            }
            0x05 => {
                r.varint().unwrap();
                r.take(8).unwrap();
                let stage = r.byte().unwrap();
                assert!(stage <= 9 || stage == 255);
                r.finish().unwrap();
            }
            0x31 => {
                let cx = r.varint().unwrap();
                let cz = r.varint().unwrap();
                let pos = ChunkPos { x: cx, z: cz };
                let mut masks = [0u32; 4];
                for mask in &mut masks {
                    let bytes = r.array(4).unwrap();
                    let mut raw = [0u8; 4];
                    raw[..bytes.len()].copy_from_slice(bytes);
                    *mask = u32::from_le_bytes(raw);
                }
                let sky_n = r.varint().unwrap();
                assert!((0..=26).contains(&sky_n));
                for _ in 0..sky_n {
                    assert_eq!(r.array(2048).unwrap().len(), 2048);
                }
                let block_n = r.varint().unwrap();
                assert!((0..=26).contains(&block_n));
                let mut block_arrays = Vec::with_capacity(block_n as usize);
                for _ in 0..block_n {
                    let data: [u8; 2048] = r.array(2048).unwrap().try_into().unwrap();
                    block_arrays.push(data);
                }
                r.finish().unwrap();
                let mut o = observation.lock().unwrap();
                o.light_updates += 1;
                o.light_bytes_received += packet.len();
                let mut next_block = block_arrays.into_iter();
                for bit in 0..26u32 {
                    let sy = bit as i32 - 5;
                    if (masks[1] & (1 << bit)) != 0 {
                        let array = next_block.next().expect("block light array for set bit");
                        o.block_light_sections.insert((pos, sy), array);
                    } else if (masks[3] & (1 << bit)) != 0 {
                        o.block_light_sections.remove(&(pos, sy));
                    }
                }
                assert!(next_block.next().is_none());
            }
            0x04 => {
                observation
                    .lock()
                    .unwrap()
                    .block_acks
                    .push(r.varint().unwrap());
                r.finish().unwrap();
            }
            0x02 => {
                let entity = r.varint().unwrap();
                assert!(
                    entities.contains_key(&entity)
                        || Some(entity) == self_id
                        || observation
                            .lock()
                            .unwrap()
                            .sim_entities
                            .contains_key(&entity)
                );
                match r.byte().unwrap() {
                    1 => observation.lock().unwrap().crits += 1,
                    // `ClientboundAnimatePacket.WAKE_UP`.
                    0 => observation.lock().unwrap().wake_ups += 1,
                    other => panic!("unexpected animate action {other}"),
                }
                r.finish().unwrap();
            }
            0x86 => {
                r.varint().unwrap();
                let n = r.varint().unwrap();
                assert!((1..=5).contains(&n));
                for _ in 0..n {
                    let key = r.varint().unwrap();
                    assert!([1, 2, 3, 5, 26, wire::items::KNOCKBACK_ATTRIBUTE].contains(&key));
                    let val = f64::from_be_bytes(r.take(8).unwrap().try_into().unwrap());
                    if key == 26 {
                        observation.lock().unwrap().movement_speed = Some(val);
                    }
                    let m = r.varint().unwrap();
                    assert!((0..=1).contains(&m));
                    for _ in 0..m {
                        r.string(64).unwrap();
                        r.take(8).unwrap();
                        r.varint().unwrap();
                    }
                }
                r.finish().unwrap();
            }
            0x87 => {
                let ent = r.varint().unwrap();
                let effect_id = r.varint().unwrap();
                let amp = r.varint().unwrap();
                let dur = r.varint().unwrap();
                let _flags = r.byte().unwrap();
                r.finish().unwrap();
                // Join-time effects precede the player list that names us.
                if Some(ent) == self_id || self_id.is_none() {
                    observation
                        .lock()
                        .unwrap()
                        .mob_effects
                        .insert(effect_id, (amp, dur));
                }
            }
            0x4f => {
                let ent = r.varint().unwrap();
                let effect_id = r.varint().unwrap();
                r.finish().unwrap();
                if Some(ent) == self_id {
                    observation.lock().unwrap().mob_effects.remove(&effect_id);
                }
            }
            0x77 => {
                // Holder<SoundEvent> wire: REFERENCE = VarInt(runtimeId + 1)
                // (ByteBufCodecs.java:738-744; the sound registry is not
                // synchronized, so resolve the name locally in bootstrap
                // order); INLINE fallback = VarInt 0 + identifier +
                // boolean(false), unknown names only.
                let holder = r.varint().unwrap();
                let owned;
                let name = if holder == 0 {
                    let inline = r.string(128).unwrap();
                    assert!(!r.boolean().unwrap());
                    inline
                } else {
                    owned = format!(
                        "minecraft:{}",
                        smolmc_protocol_777::pvp::sound_ids::SOUND_EVENTS[(holder - 1) as usize]
                    );
                    owned.as_str()
                };
                let chest = matches!(
                    name,
                    "minecraft:block.chest.open" | "minecraft:block.chest.close"
                );
                let block = name.starts_with("minecraft:block.");
                let entity_sound = name.starts_with("minecraft:entity.");
                let item_sound = name.starts_with("minecraft:item.");
                assert!(block || entity_sound || item_sound);
                let cat = r.varint().unwrap();
                assert!(matches!(cat, 4..=7));
                r.take(12).unwrap();
                let vol = f32::from_be_bytes(r.take(4).unwrap().try_into().unwrap());
                let pitch = f32::from_be_bytes(r.take(4).unwrap().try_into().unwrap());
                match name {
                    // Wave 2: `BlocksAttacks` sounds (disable 0.8, block 1)
                    // with pitch `0.8 + random * 0.4`.
                    "minecraft:item.shield.break" | "minecraft:item.shield.block" => {
                        assert_eq!(cat, 7);
                        assert!(vol == 0.8 || vol == 1.0);
                        assert!((0.8..=1.2).contains(&pitch));
                    }
                    "minecraft:entity.generic.extinguish_fire" => {
                        assert_eq!(cat, 7);
                        assert_eq!(vol, 0.7);
                        assert!((1.2..=2.0).contains(&pitch));
                    }
                    "minecraft:entity.generic.burn" => {
                        assert_eq!(cat, 7);
                        assert_eq!(vol, 0.4);
                        assert!((2.0..2.4).contains(&pitch));
                    }
                    "minecraft:entity.creeper.primed" => {
                        assert_eq!(cat, 5);
                        assert_eq!(vol, 1.0);
                        assert_eq!(pitch, 0.5);
                    }
                    "minecraft:entity.skeleton.shoot" => {
                        assert_eq!(cat, 5);
                        assert_eq!(vol, 1.0);
                        assert!((0.833..=1.25).contains(&pitch));
                    }
                    "minecraft:entity.arrow.shoot" => {
                        // `BowItem.releaseUsing`: pitch
                        // `1 / (nextFloat() * 0.4 + 1.2) + pow * 0.5`.
                        // The wall-clock draw makes `pow` timing-dependent
                        // (charged shots land 1.125..=1.333; a late release
                        // under load drops toward the uncharged floor
                        // 0.625), so pin the full formula envelope.
                        assert_eq!(cat, 7);
                        assert_eq!(vol, 1.0);
                        assert!((0.6..=1.35).contains(&pitch), "arrow shoot pitch {pitch}");
                    }
                    // S1-B consumable sounds (`Consumable.
                    // emitParticlesAndSounds`, Consumable.java:96-104):
                    // EAT chew = PLAYERS(7), vol `nextBoolean ? 0.5 : 1.0`,
                    // pitch `triangle(1.0, 0.2)`; food completion adds a
                    // NEUTRAL(6) burst at vol 1.0 / `triangle(1.0, 0.4)`
                    // plus the PLAYERS burp.
                    "minecraft:entity.generic.eat" => {
                        if cat == 6 {
                            assert_eq!(vol, 1.0);
                            assert!((0.6..=1.4).contains(&pitch), "eat burst pitch {pitch}");
                        } else {
                            assert_eq!(cat, 7);
                            assert!(vol == 0.5 || vol == 1.0);
                            assert!((0.8..=1.2).contains(&pitch), "eat chew pitch {pitch}");
                        }
                    }
                    // DRINK sounds (potion/milk chew + completion bursts at
                    // vol 0.5 / `randomBetween(0.9, 1.0)`); the honey bottle
                    // is DRINK-animated but food-animated completion reuses
                    // the NEUTRAL burst formula.
                    "minecraft:item.honey_bottle.drink" | "minecraft:entity.generic.drink" => {
                        if cat == 6 {
                            assert_eq!(vol, 1.0);
                            assert!((0.6..=1.4).contains(&pitch), "drink burst pitch {pitch}");
                        } else {
                            assert_eq!(cat, 7);
                            assert_eq!(vol, 0.5);
                            assert!((0.9..1.0).contains(&pitch), "drink pitch {pitch}");
                        }
                    }
                    "minecraft:entity.player.burp" => {
                        assert_eq!(cat, 7);
                        assert_eq!(vol, 0.5);
                        assert!((0.9..1.0).contains(&pitch), "burp pitch {pitch}");
                    }
                    // S3-fall viewer sounds (`LivingEntity.causeFallDamage`,
                    // LivingEntity.java:1917-1922): faller-excluded PLAYERS
                    // voice at 1.0/1.0 plus the block fall sound at 0.5/0.75.
                    "minecraft:entity.player.big_fall" | "minecraft:entity.player.small_fall" => {
                        assert_eq!(cat, 7);
                        assert_eq!(vol, 1.0);
                        assert_eq!(pitch, 1.0);
                    }
                    "minecraft:block.grass.fall" => {
                        assert_eq!(cat, 7);
                        assert_eq!(vol, 0.5);
                        assert_eq!(pitch, 0.75);
                    }
                    _ => {
                        assert!(vol == if chest { 0.5 } else { 1. } || vol == 4.0);
                        assert_eq!(pitch, 1.0);
                    }
                }
                r.take(8).unwrap();
                r.finish().unwrap();
                *observation
                    .lock()
                    .unwrap()
                    .sounds
                    .entry(name.to_owned())
                    .or_default() += 1;
            }
            0x30 => {
                let particle = r.varint().unwrap();
                assert!([77, 14, wire::pvp::PARTICLE_SMOKE].contains(&particle));
                assert!(!r.boolean().unwrap());
                assert!(!r.boolean().unwrap());
                r.take(48).unwrap();
                let count = r.varint().unwrap();
                assert!((0..=10).contains(&count));
                assert_eq!(r.varint().unwrap(), 0);
                r.finish().unwrap();
                if particle == 77 {
                    assert_eq!(count, 0);
                    observation.lock().unwrap().sweeps += 1;
                } else if particle == wire::pvp::PARTICLE_SMOKE {
                    observation.lock().unwrap().smoke += 1;
                }
            }
            0x16 => {
                let group = r.string(256).unwrap().to_owned();
                let ticks = r.varint().unwrap();
                r.finish().unwrap();
                observation.lock().unwrap().cooldowns.push((group, ticks));
            }
            0x24 => {
                let center = std::array::from_fn(|_| {
                    f64::from_be_bytes(r.take(8).unwrap().try_into().unwrap())
                });
                let _radius = f32::from_be_bytes(r.take(4).unwrap().try_into().unwrap());
                let block_count = i32::from_be_bytes(r.take(4).unwrap().try_into().unwrap());
                let has_kb = r.boolean().unwrap();
                if has_kb {
                    r.take(24).unwrap();
                }
                assert_eq!(r.varint().unwrap(), 0x1d);
                assert_eq!(r.varint().unwrap(), 0);
                assert_eq!(r.string(128).unwrap(), "minecraft:entity.generic.explode");
                assert!(!r.boolean().unwrap());
                assert_eq!(r.varint().unwrap(), 0);
                assert!(r.boolean().unwrap());
                r.finish().unwrap();
                observation
                    .lock()
                    .unwrap()
                    .explosions
                    .push((center, block_count, has_kb));
            }
            0x73 => {
                r.take(8).unwrap();
                let n = r.varint().unwrap();
                let mut latest = None;
                for _ in 0..n {
                    let _clock = r.varint().unwrap();
                    let mut ticks = 0i64;
                    let mut shift = 0u32;
                    loop {
                        let b = r.byte().unwrap();
                        ticks |= i64::from(b & 0x7f) << shift;
                        if (b & 0x80) == 0 {
                            break;
                        }
                        shift += 7;
                        assert!(shift < 64);
                    }
                    r.take(8).unwrap();
                    // The overworld clock comes first; a full sync also
                    // lists the (independent) End clock.
                    latest = latest.or(Some(ticks));
                }
                r.finish().unwrap();
                if let Some(ticks) = latest {
                    observation.lock().unwrap().day_time = Some(ticks);
                }
            }
            0x6c => {
                let name = r.string(64).unwrap().to_owned();
                let method = r.byte().unwrap();
                let mut o = observation.lock().unwrap();
                if method == 0 || method == 2 {
                    assert_eq!(
                        o.scoreboard_objectives.contains(&name),
                        method == 2,
                        "objective lifecycle"
                    );
                    o.scoreboard_objectives.insert(name);
                    assert_eq!(r.byte().unwrap(), 8);
                    let len = u16::from_be_bytes(r.take(2).unwrap().try_into().unwrap());
                    let title = String::from_utf8(r.take(len as usize).unwrap().to_vec()).unwrap();
                    let _render_type = r.varint().unwrap();
                    let _has_num_fmt = r.boolean().unwrap();
                    o.scoreboard_title = Some(title);
                } else {
                    o.scoreboard_objectives.remove(&name);
                    o.scoreboard_title = None;
                    o.scoreboard_scores.clear();
                }
                r.finish().unwrap();
            }
            0x64 => {
                let _slot = r.varint().unwrap();
                let _name = r.string(64).unwrap();
                r.finish().unwrap();
            }
            0x70 => {
                let owner = r.string(128).unwrap().to_owned();
                let _obj = r.string(64).unwrap();
                let score = r.varint().unwrap();
                if r.boolean().unwrap() {
                    assert_eq!(r.byte().unwrap(), 8);
                    let len = u16::from_be_bytes(r.take(2).unwrap().try_into().unwrap());
                    r.take(len as usize).unwrap();
                }
                assert!(!r.boolean().unwrap());
                r.finish().unwrap();
                observation
                    .lock()
                    .unwrap()
                    .scoreboard_scores
                    .push((owner, score));
            }
            0x50 => {
                let owner = r.string(128).unwrap().to_owned();
                if r.boolean().unwrap() {
                    let _obj = r.string(64).unwrap();
                }
                r.finish().unwrap();
                observation
                    .lock()
                    .unwrap()
                    .scoreboard_scores
                    .retain(|(name, _)| name != &owner);
            }
            0x74 | 0x72 | 0x59 => {
                assert_eq!(r.byte().unwrap(), 8);
                let len = u16::from_be_bytes(r.take(2).unwrap().try_into().unwrap());
                let text = String::from_utf8(r.take(len as usize).unwrap().to_vec()).unwrap();
                r.finish().unwrap();
                let mut o = observation.lock().unwrap();
                match id {
                    0x74 => o.titles.push(text),
                    0x72 => o.subtitles.push(text),
                    _ => o.actionbars.push(text),
                }
            }
            0x75 => {
                r.take(12).unwrap();
                r.finish().unwrap();
            }
            0x0e => {
                let _reset = r.boolean().unwrap();
                r.finish().unwrap();
            }
            0x09 => {
                let uuid: [u8; 16] = r.take(16).unwrap().try_into().unwrap();
                let action = r.varint().unwrap();
                match action {
                    0 => {
                        assert_eq!(r.byte().unwrap(), 8);
                        let len = u16::from_be_bytes(r.take(2).unwrap().try_into().unwrap());
                        r.take(len as usize).unwrap();
                        r.take(4).unwrap();
                        let _color = r.varint().unwrap();
                        let _overlay = r.varint().unwrap();
                        let _flags = r.byte().unwrap();
                    }
                    1 => {}
                    2 => {
                        r.take(4).unwrap();
                    }
                    3 => {
                        assert_eq!(r.byte().unwrap(), 8);
                        let len = u16::from_be_bytes(r.take(2).unwrap().try_into().unwrap());
                        r.take(len as usize).unwrap();
                    }
                    other => panic!("unexpected boss event action {other}"),
                }
                r.finish().unwrap();
                observation.lock().unwrap().bossbars.push((uuid, action));
            }
            0x27 => {
                let event = r.byte().unwrap();
                let param = f32::from_be_bytes(r.take(4).unwrap().try_into().unwrap());
                r.finish().unwrap();
                let mut o = observation.lock().unwrap();
                o.game_events.push((event, param));
                if event == 3 {
                    o.gamemode = Some(param as u8);
                }
            }
            0x41 => {
                let flags = r.byte().unwrap();
                r.take(8).unwrap();
                r.finish().unwrap();
                observation.lock().unwrap().abilities_flags = Some(flags);
            }
            // ChangeDifficulty (join, respawn, `/difficulty`): VarInt id,
            // locked flag.
            0x0a => {
                assert!(r.varint().unwrap() <= 3);
                r.boolean().unwrap();
                r.finish().unwrap();
            }
            // SetExperience (`ServerPlayer.doTick` after join and respawn),
            // border (`InitializeBorder`, `SetBorder*`) and tick-rate
            // (`TickingState`, `TickingStep`) state from `sendLevelInfo`.
            // 0x03 AwardStats: stat deltas (vl suite covers the wire
            // contract); the legacy probe tolerates them like other
            // ambient state packets. Join-sequence additions: 0x6b SetHeldSlot
            // (`ClientboundSetHeldSlotPacket`, `PlayerList.placeNewPlayer`),
            // 0x4d RecipeBookSettings stream (`RecipeBookSettings.STREAM_CODEC`,
            // `ServerRecipeBook.sendInitialRecipeBook` step 7), 0x53
            // PostEffects (`ClientboundPostEffectsPacket`,
            // `ServerPlayer.sendPostEffects`, always sent during
            // `placeNewPlayer`; a new player has none), 0x00 bundle
            // delimiter (`ClientboundBundleDelimiterPacket`, zero payload;
            // every live bundle frames `[delimiter, sub-packets, delimiter]`)
            // and 0x14 SetSlot (`ClientboundContainerSetSlotPacket`, the
            // join inventory state-id-1 sync).
            0x63
            | 0x60
            | 0x0c
            | 0x69
            | 0x2c
            | 0x5a..=0x5e
            | 0x82
            | 0x83
            | 0x6b
            | 0x4d
            | 0x53
            | 0x00
            | 0x14
            | 0x03 => {}
            other => panic!("unexpected probe packet {other:x}"),
        }
        if matches!(id, 0x01 | 0x4e) {
            observation.lock().unwrap().entities = entities.clone();
        }
    }
}

#[tokio::test]
async fn two_peers_wire_chat_pose_rejoin_and_spoof_isolation() {
    let server = Server::start().await;
    let a = Client::start(server.address, true, false).await;
    let b = Client::start(server.address, true, false).await;
    tokio::time::sleep(Duration::from_millis(2200)).await;
    let b = b.stop().await;
    assert!(b.spawns >= 1 && b.positions > 5 && b.crouches > 0 && b.chats >= 2 && !b.server_closed);
    let bad = Client::start(server.address, false, true).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(bad.stop().await.server_closed);
    let c = Client::start(server.address, false, false).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!c.stop().await.server_closed);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let a = a.stop().await;
    assert!(
        a.spawns >= 3
            && a.removes >= 3
            && a.positions > 5
            && a.crouches > 0
            && a.chats >= 2
            && !a.server_closed
    );
    let (s, n) = server.stop().await;
    assert_eq!(s.active_replicas, 0);
    assert_eq!(s.visible_edges, 0);
    assert_eq!(s.slow_viewers, 0);
    assert_eq!(n.frame_bytes_retained, 0);
    assert_eq!(n.active, 0);
    assert_eq!(n.protocol_errors, 1);
}

/// Run as separate server/client test processes for RSS/CPU isolation. No
/// production binary can enable this private test harness.
#[tokio::test]
#[ignore = "explicit separate-process resource workload"]
async fn active_play_resource_probe() {
    let role = std::env::var("SMOLMC_PROBE_ROLE").expect("probe role");
    let ready = PathBuf::from(std::env::var("SMOLMC_PROBE_READY").unwrap());
    let report = PathBuf::from(std::env::var("SMOLMC_PROBE_REPORT").unwrap());
    let soak = std::env::var("SMOLMC_PROBE_SOAK").as_deref() == Ok("1");
    if role == "server" {
        let worlds: usize = std::env::var("SMOLMC_PROBE_WORLDS")
            .unwrap_or_else(|_| "1".into())
            .parse()
            .unwrap();
        let pvp = std::env::var("SMOLMC_PROBE_PVP").as_deref() == Ok("1");
        let mut server = if soak {
            assert_eq!(worlds, 2);
            let service = Arc::new(
                Service::with_terrain_instances(
                    1,
                    WorldProfile::builder(),
                    terrain_fixture(),
                    [8., 64., 8.],
                )
                .unwrap(),
            );
            service
                .configure_pvp(gameplay::Config {
                    enabled: true,
                    spawn: [8., 64., 8.],
                })
                .unwrap();
            service
                .configure_items(gameplay::ItemConfig {
                    policy: gameplay::InventoryPolicy::ItemsKeep,
                    ..Default::default()
                })
                .unwrap();
            let server = Server::serve_service(service, worlds, true).await;
            seed_soak_terrain(&server).await;
            server
        } else if let Ok(path) = std::env::var("SMOLMC_PROBE_IMPORT") {
            let service = Arc::new(
                Service::import_instances(
                    1,
                    WorldProfile::builder(),
                    std::path::Path::new(&path),
                    ImportBounds {
                        min: [-16, -64, -80],
                        max: [48, 320, -16],
                    },
                    None,
                    true,
                )
                .unwrap(),
            );
            let edits = (5..=11)
                .flat_map(|x| (-43..=-37).map(move |z| ([x, 199, z], Material::Stone)))
                .collect();
            service
                .edit_terrain(service.default_world().unwrap(), edits)
                .await
                .unwrap();
            service
                .configure_pvp(gameplay::Config {
                    enabled: pvp,
                    spawn: [8., if pvp { 200. } else { 201. }, -40.],
                })
                .unwrap();
            if std::env::var("SMOLMC_PROBE_ITEMS").as_deref() == Ok("1") {
                service
                    .configure_items(gameplay::ItemConfig {
                        policy: gameplay::InventoryPolicy::ItemsKeep,
                        ..Default::default()
                    })
                    .unwrap();
            }
            Server::serve_service(service, worlds, true).await
        } else {
            Server::configured(worlds, false, pvp).await
        };
        let bridge = std::env::var("SMOLMC_PROBE_BRIDGE_DIRECTORY")
            .ok()
            .map(|path| {
                crate::java_bridge_fixture::Bridge::start(
                    Arc::clone(&server.service),
                    std::path::Path::new(&path),
                    crate::java_bridge_fixture::Access::Control,
                )
                .unwrap()
            });
        let mut stop =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).unwrap();
        let mut sample =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::user_defined1()).unwrap();
        let mut churn =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::user_defined2()).unwrap();
        std::fs::write(
            &ready,
            serde_json::json!({"address":server.address.to_string(),"pid":std::process::id()})
                .to_string(),
        )
        .unwrap();
        loop {
            tokio::select! {
                _=stop.recv()=>break,
                _=sample.recv()=>{
                    let value=serde_json::json!({"perf":crate::perf::snapshot(),"sessions":format!("{:?}",server.service.metrics.snapshot()),"network":format!("{:?}",server.network.snapshot())});
                    let path=ready.with_extension("sample");let temporary=ready.with_extension("temporary");
                    std::fs::write(&temporary,value.to_string()).unwrap();std::fs::rename(temporary,path).unwrap();
                },
                _=churn.recv(),if soak=>{
                    churn_soak_worlds(&mut server).await;
                    std::fs::write(ready.with_extension("churn"),"ready").unwrap();
                }
            }
        }
        if let Some(bridge) = bridge {
            bridge.shutdown().await.unwrap();
        }
        let (s, n) = server.stop().await;
        std::fs::write(
            report,
            serde_json::json!({"sessions":format!("{s:?}"),"network":format!("{n:?}")}).to_string(),
        )
        .unwrap();
    } else {
        let meta: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&ready).unwrap()).unwrap();
        let address = meta["address"].as_str().unwrap().parse().unwrap();
        let count: usize = std::env::var("SMOLMC_PROBE_PLAYERS")
            .unwrap()
            .parse()
            .unwrap();
        assert!((1..=512).contains(&count));
        let mut clients = Vec::new();
        if soak {
            exercise_soak_items(address).await;
        }
        for base in (0..count).step_by(16) {
            let mut joining = tokio::task::JoinSet::new();
            for i in base..(base + 16).min(count) {
                joining.spawn(Client::start(address, i == 0, false));
            }
            while let Some(client) = joining.join_next().await {
                clients.push(client.unwrap());
            }
        }
        std::fs::write(ready.with_extension("clients"), "ready").unwrap();
        let seconds: u64 = std::env::var("SMOLMC_PROBE_SECONDS")
            .unwrap()
            .parse()
            .unwrap();
        tokio::time::sleep(Duration::from_secs(seconds)).await;
        if soak {
            for client in &clients {
                let observation = client.observe();
                assert_ne!(observation.self_entity, 0);
                assert!(
                    observation
                        .entities
                        .keys()
                        .all(|peer| peer % 2 == observation.self_entity % 2)
                );
            }
        }
        let mut totals = Stats::default();
        let mut closed_clients = 0usize;
        for client in clients {
            let s = client.stop().await;
            closed_clients += usize::from(s.server_closed);
            totals.chunks += s.chunks;
            totals.spawns += s.spawns;
            totals.removes += s.removes;
            totals.positions += s.positions;
            totals.poses += s.poses;
            totals.crouches += s.crouches;
            totals.chats += s.chats;
            totals.keepalives += s.keepalives;
        }
        std::fs::write(report,serde_json::json!({"totals":format!("{totals:?}"),"players":count,"measurement_seconds":seconds,"closed_clients":closed_clients}).to_string()).unwrap();
    }
}

async fn seed_soak_terrain(server: &Server) {
    server
        .service
        .edit_terrain(server.worlds[0], vec![([10, 64, 8], Material::Stone)])
        .await
        .unwrap();
}

async fn churn_soak_worlds(server: &mut Server) {
    timeout(Duration::from_secs(3), async {
        while server.network.snapshot().active != 0 || !server.service.worlds.empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    for world in &mut server.worlds {
        server.service.park_world(*world).unwrap();
        let resources = server.service.world_resources(*world).unwrap();
        assert_eq!(
            (
                resources.players,
                resources.owned_tasks,
                resources.owned_timers
            ),
            (0, 0, 0)
        );
        *world = server.service.reset_world(*world).unwrap();
        assert_eq!(server.service.world_resources(*world).unwrap().edits, 0);
    }
    let clone = server.service.clone_world(server.worlds[0]).unwrap();
    server.service.destroy_world(clone).unwrap();
    seed_soak_terrain(server).await;
}

async fn exercise_soak_items(address: std::net::SocketAddr) {
    // An even number of sessions keeps the next round's round-robin routing stable.
    let miner = Client::stationary(address).await;
    let isolated = Client::stationary(address).await;
    let observer = Client::stationary(address).await;
    let other = Client::stationary(address).await;
    let pickaxe = miner.observe().stacks[37];
    assert_eq!(pickaxe.id(), wire::pvp::Item::IronPickaxe.id());
    miner.send(vec![0x36, 0, 1]).await;
    miner.send(item_dig(0, [10, 64, 8], 1)).await;
    miner.wait(|o| o.block_acks.contains(&1)).await;
    tokio::time::sleep(Duration::from_millis(450)).await;
    miner.send(item_dig(3, [10, 64, 8], 2)).await;
    miner
        .wait(|o| o.stacks[37].damage() == pickaxe.damage() + 1)
        .await;
    observer.wait(|o| !o.items.is_empty()).await;
    assert!(isolated.observe().items.is_empty() && other.observe().items.is_empty());
    tokio::time::sleep(Duration::from_millis(600)).await;
    let mut movement = login::Encoder::new(0x1e);
    for value in [9.3f64, 64., 8.] {
        movement.raw(&value.to_be_bytes());
    }
    movement.byte(1);
    miner.send(movement.finish()).await;
    miner.wait(|o| o.pickups >= 1 && o.items.is_empty()).await;
    for client in [miner, observer, isolated, other] {
        assert!(!client.stop().await.server_closed);
    }
}

#[tokio::test]
async fn m2a_wire_isolation_edits_switch_reset_destroy_and_cleanup() {
    let server = Server::partitioned(2).await;
    let world_a = server.worlds[0];
    let world_b = server.worlds[1];
    // Round-robin trusted routing, simultaneous players in identical coordinates.
    let a = Client::start(server.address, true, false).await; // entity 1, A
    let b = Client::start(server.address, true, false).await; // entity 2, B
    let c = Client::start(server.address, false, false).await; // entity 3, A
    let d = Client::start(server.address, false, false).await; // entity 4, B
    a.wait(|o| {
        o.entities.keys().copied().collect::<HashSet<_>>() == HashSet::from([3])
            && !o.chats.is_empty()
    })
    .await;
    b.wait(|o| {
        o.entities.keys().copied().collect::<HashSet<_>>() == HashSet::from([4])
            && !o.chats.is_empty()
    })
    .await;
    for client in [&a, &c] {
        assert!(
            client
                .observe()
                .chats
                .iter()
                .all(|m| m.contains("<Probe1>"))
        );
    }
    for client in [&b, &d] {
        assert!(
            client
                .observe()
                .chats
                .iter()
                .all(|m| m.contains("<Probe2>"))
        );
    }
    let block = [8, 62, 8];
    server
        .service
        .edit_world(world_a, block, Material::Air)
        .unwrap();
    a.wait(|o| o.blocks.get(&block) == Some(&0)).await;
    c.wait(|o| o.blocks.get(&block) == Some(&0)).await;
    assert!(!b.observe().blocks.contains_key(&block));
    assert!(!d.observe().blocks.contains_key(&block));
    server
        .service
        .edit_world(world_a, block, Material::Stone)
        .unwrap();
    a.wait(|o| o.blocks.get(&block) == Some(&1)).await;
    assert_eq!(
        server.service.reset_world(world_a),
        Err(WorldError::Occupied)
    );
    assert_eq!(
        server.service.destroy_world(world_b),
        Err(WorldError::Occupied)
    );
    let target_block = [-1, 62, -17];
    server
        .service
        .edit_world(world_b, target_block, Material::Air)
        .unwrap();
    b.wait(|o| o.blocks.get(&target_block) == Some(&0)).await;
    server.service.switch_player(1, world_b).unwrap();
    a.wait(|o| {
        o.teleports == 2
            && o.unloads == 49
            && o.chunks == 98
            && o.entities.keys().copied().collect::<HashSet<_>>() == HashSet::from([2, 4])
    })
    .await;
    c.wait(|o| o.entities.is_empty()).await;
    b.wait(|o| o.entities.keys().copied().collect::<HashSet<_>>() == HashSet::from([1, 4]))
        .await;
    a.wait(|o| o.blocks.get(&target_block) == Some(&0)).await;
    assert!(!a.observe().blocks.contains_key(&block));
    assert!(!a.stop().await.server_closed);
    assert!(!b.stop().await.server_closed);
    assert!(!c.stop().await.server_closed);
    assert!(!d.stop().await.server_closed);
    timeout(Duration::from_secs(2), async {
        while !server.service.worlds.empty() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let renewed = server.service.reset_world(world_a).unwrap();
    assert_eq!(
        server.service.edit_world(world_a, block, Material::Air),
        Err(WorldError::StaleHandle)
    );
    server.service.destroy_world(renewed).unwrap();
    server.service.destroy_world(world_b).unwrap();
    assert_eq!(
        server.service.edit_world(world_b, block, Material::Air),
        Err(WorldError::UnknownInstance)
    );
    let (s, n) = server.stop().await;
    assert_eq!(s.active_replicas, 0);
    assert_eq!(s.visible_edges, 0);
    assert_eq!(n.active, 0);
    assert_eq!(n.frame_bytes_retained, 0);
    assert_eq!(n.protocol_errors, 0);
    assert_eq!(n.timeouts, 0);
    assert_eq!(n.task_failures, 0);
}

#[tokio::test]
async fn m2b_cloned_worlds_replay_shared_edits_then_diverge_on_the_wire() {
    let server = Server::partitioned_mode(2, true).await;
    let a_world = server.worlds[0];
    let b_world = server.worlds[1];
    let pos = [8, 62, 8];
    let shared = server.service.world_overlay_memory().charged_bytes;
    let a = Client::start(server.address, false, false).await;
    let b = Client::start(server.address, false, false).await;
    let c = Client::start(server.address, false, false).await;
    let d = Client::start(server.address, false, false).await;
    for client in [&a, &b, &c, &d] {
        client.wait(|o| o.blocks.get(&pos) == Some(&0)).await;
    }
    assert_eq!(server.service.world_overlay_memory().charged_bytes, shared);
    server
        .service
        .edit_world_batch(
            a_world,
            &[(pos, Material::Stone), ([-1, 62, -17], Material::Air)],
        )
        .unwrap();
    for client in [&a, &c] {
        client
            .wait(|o| o.blocks.get(&pos) == Some(&1) && o.blocks.get(&[-1, 62, -17]) == Some(&0))
            .await;
    }
    for client in [&b, &d] {
        assert_eq!(client.observe().blocks.get(&pos), Some(&0));
        assert!(!client.observe().blocks.contains_key(&[-1, 62, -17]));
    }
    assert!(!a.stop().await.server_closed);
    assert!(!b.stop().await.server_closed);
    assert!(!c.stop().await.server_closed);
    assert!(!d.stop().await.server_closed);
    timeout(Duration::from_secs(2), async {
        while !server.service.worlds.empty() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    server.service.destroy_world(a_world).unwrap();
    server.service.destroy_world(b_world).unwrap();
    assert_eq!(server.service.world_overlay_memory().charged_bytes, 0);
    let (s, n) = server.stop().await;
    assert_eq!(s.active_replicas + s.visible_edges, 0);
    assert_eq!(
        (
            n.active,
            n.frame_bytes_retained,
            n.protocol_errors,
            n.timeouts,
            n.task_failures
        ),
        (0, 0, 0, 0, 0)
    );
}

/// The exact production bridge source is linked only into this private fixture,
/// against cfg(test) Service, so no offline authentication API enters the binary.
#[tokio::test]
#[ignore = "requires compiled Java SDK; scripts/java-check.sh then explicit invocation"]
async fn java_sidecar_controls_real_encrypted_play() {
    let server = Server::partitioned(2).await;
    let directory = std::env::temp_dir().join(format!("smc-java-{}", std::process::id()));
    let bridge = crate::java_bridge_fixture::Bridge::start(
        Arc::clone(&server.service),
        &directory,
        crate::java_bridge_fixture::Access::Control,
    )
    .unwrap();
    let a = Client::start(server.address, false, false).await;
    let b = Client::start(server.address, false, false).await;
    assert!(a.observe().entities.is_empty() && b.observe().entities.is_empty());
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut java = std::process::Command::new("java")
        .arg("-ea")
        .arg("-cp")
        .arg(root.join("target/java/classes"))
        .arg("dev.smolmc.PlayerIntegration")
        .arg(&directory)
        .spawn()
        .unwrap();
    let status = timeout(Duration::from_secs(20), async {
        loop {
            if let Some(status) = java.try_wait().unwrap() {
                break status;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert!(status.success());
    assert!(
        server.service.metrics.snapshot().movements >= 60,
        "moving players progress during Java event flood"
    );
    a.wait(|o| {
        o.teleports >= 2
            && o.entities.contains_key(&2)
            && o.system_messages
                .iter()
                .any(|m| m.contains("Java arena message"))
            && o.blocks.get(&[8, 62, 8]) == Some(&0)
    })
    .await;
    b.wait(|o| {
        o.entities.contains_key(&1)
            && o.system_messages
                .iter()
                .any(|m| m.contains("Java arena message"))
            && o.blocks.get(&[8, 62, 8]) == Some(&0)
    })
    .await;
    assert!(a.observe().unloads >= 25);
    a.stop().await;
    b.stop().await;
    bridge.shutdown().await.unwrap();
    assert!(!directory.exists());
    let (s, n) = server.stop().await;
    assert_eq!(s.active_replicas, 0);
    assert_eq!(n.active, 0);
    assert_eq!(n.protocol_errors, 0);
}

#[tokio::test]
#[ignore = "requires compiled Java SDK; scripts/java-check.sh then explicit invocation"]
async fn java_arena_command_checks_online_identity_and_world() {
    let server = Server::partitioned(2).await;
    let directory = std::env::temp_dir().join(format!("smc-arena-java-{}", std::process::id()));
    let bridge = crate::java_bridge_fixture::Bridge::start(
        Arc::clone(&server.service),
        &directory,
        crate::java_bridge_fixture::Access::Control,
    )
    .unwrap();
    let allowed = Client::stationary(server.address).await;
    let other_world = Client::stationary(server.address).await;
    let other_player = Client::stationary(server.address).await;
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut java = std::process::Command::new("java")
        .args(["-Xmx64m", "-ea", "-cp"])
        .arg(root.join("target/java/classes"))
        .arg("dev.smolmc.ArenaCommandIntegration")
        .arg(&directory)
        .spawn()
        .unwrap();
    let advertised = |o: &Observation| o.commands.iter().any(|cmd| cmd == "arena_ready");
    let denials = |o: &Observation| {
        o.system_messages
            .iter()
            .filter(|m| *m == "command.unknown.command")
            .count()
    };
    let slash = |text| {
        let mut packet = login::Encoder::new(7);
        packet.string(text);
        packet.finish()
    };
    allowed.wait(advertised).await;
    for client in [&other_player, &other_world] {
        client.wait(|o| o.command_trees >= 2).await;
        assert!(!advertised(&client.observe()));
    }
    other_player.send(slash("arena_ready wrong_player")).await;
    other_player.wait(|o| denials(o) == 1).await;

    server.service.switch_player(1, server.worlds[1]).unwrap();
    allowed.wait(|o| !advertised(o)).await;
    allowed.send(slash("arena_ready wrong_world")).await;
    allowed.wait(|o| denials(o) == 1).await;

    server.service.switch_player(1, server.worlds[0]).unwrap();
    allowed.wait(advertised).await;
    allowed.send(slash("arena_ready good")).await;
    allowed
        .wait(|o| o.system_messages.iter().any(|m| m.contains("Arena ready")))
        .await;
    let status = timeout(Duration::from_secs(5), async {
        loop {
            if let Some(status) = java.try_wait().unwrap() {
                break status;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert!(status.success());
    allowed.wait(|o| !advertised(o)).await;

    for client in [allowed, other_world, other_player] {
        assert!(!client.stop().await.server_closed);
    }
    bridge.shutdown().await.unwrap();
    let (sessions, network) = server.stop().await;
    assert_eq!(sessions.active_replicas, 0);
    assert_eq!(network.active, 0);
    assert_eq!(network.protocol_errors, 0);
}

fn probe_item(r: &mut Reader<'_>) -> wire::pvp::Item {
    let count = r.varint().unwrap();
    if count == 0 {
        return wire::pvp::Item::Empty;
    }
    assert!((1..=64).contains(&count));
    let id = r.varint().unwrap();
    let added = r.varint().unwrap();
    let removed = r.varint().unwrap();
    assert_eq!(removed, 0);
    assert!((0..=1).contains(&added));
    let damage = if added == 1 {
        assert_eq!(r.varint().unwrap(), wire::items::DAMAGE_COMPONENT);
        r.varint().unwrap()
    } else {
        0
    };
    wire::pvp::Item::new(id, count as u8, damage as u16).unwrap()
}
fn probe_stack(r: &mut Reader<'_>) -> i32 {
    probe_item(r).id()
}

#[tokio::test]
async fn pvp_encrypted_inventory_swing_combat_death_respawn_and_world_isolation() {
    pvp_scenario(false).await;
}
#[tokio::test]
#[ignore = "requires compiled Java SDK; explicit PvP/bridge integration"]
async fn pvp_java_sdk_observes_combat() {
    pvp_scenario(true).await;
}
async fn pvp_scenario(with_java: bool) {
    let server = Server::configured(2, false, true).await;
    let directory = std::env::temp_dir().join(format!("smc-pvp-java-{}", std::process::id()));
    let bridge = with_java.then(|| {
        crate::java_bridge_fixture::Bridge::start(
            Arc::clone(&server.service),
            &directory,
            crate::java_bridge_fixture::Access::Control,
        )
        .unwrap()
    });
    let a = Client::start(server.address, false, false).await;
    let isolated = Client::start(server.address, false, false).await;
    let b = Client::start(server.address, false, false).await;
    let ready = directory.with_extension("ready");
    let mut java = if with_java {
        let mut command = std::process::Command::new("java");
        command
            .arg("-ea")
            .arg("-cp")
            .arg(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/java/classes"))
            .arg("dev.smolmc.PvpIntegration")
            .arg(&directory)
            .arg(&ready);
        let process = command.spawn().unwrap();
        timeout(Duration::from_secs(5), async {
            while !ready.exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        Some(process)
    } else {
        None
    };
    a.wait(|o| o.equipped.get(&3) == Some(&[1045, 0])).await;
    assert_eq!(a.observe().inventory[36], 1045);
    assert_eq!(a.observe().inventory[9], 1050);
    a.send(vec![0x2e]).await;
    b.wait(|o| o.swings >= 1).await;
    a.send(vec![1, 2]).await;
    tokio::time::sleep(Duration::from_millis(70)).await;
    assert_eq!(isolated.observe().health, Some(20.));
    assert_eq!(isolated.observe().swings, 0);
    a.send(vec![0x29, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]).await;
    b.wait(|o| o.equipped.get(&1) == Some(&[0, 1045])).await;
    a.send(vec![0x29, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]).await;
    b.wait(|o| o.equipped.get(&1) == Some(&[1045, 0])).await;
    for _ in 0..4 {
        tokio::time::sleep(Duration::from_millis(660)).await;
        a.send(vec![1, 3]).await;
    }
    b.wait(|o| o.deaths == 1 && o.health == Some(0.) && o.velocities >= 1)
        .await;
    assert_eq!(isolated.observe().health, Some(20.));
    b.send(vec![0xc, 0]).await;
    b.wait(|o| o.respawns == 1 && o.teleports >= 2 && o.health == Some(20.))
        .await;
    a.wait(|o| o.equipped.get(&3) == Some(&[1045, 0])).await;
    assert_eq!(b.observe().inventory[36], 1045);
    tokio::time::sleep(Duration::from_millis(660)).await;
    b.send(vec![1, 1]).await;
    a.wait(|o| o.health.is_some_and(|h| h < 20.)).await;
    if let Some(java) = java.as_mut() {
        let status = timeout(Duration::from_secs(5), async {
            loop {
                if let Some(status) = java.try_wait().unwrap() {
                    break status;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert!(status.success());
    }
    a.stop().await;
    b.stop().await;
    isolated.stop().await;
    let reconnect = Client::start(server.address, false, false).await;
    assert_eq!(reconnect.observe().health, Some(20.));
    reconnect.stop().await;
    if let Some(bridge) = bridge {
        bridge.shutdown().await.unwrap();
        std::fs::remove_file(ready).unwrap();
    }
    let (s, n) = server.stop().await;
    assert_eq!(s.active_replicas, 0);
    assert_eq!(n.protocol_errors, 0);
    assert_eq!(n.frame_bytes_retained, 0);
}

#[tokio::test]
async fn pvp_sweep_applies_secondary_damage_and_distinct_effects() {
    let server = Server::configured(1, false, true).await;
    let a = Client::stationary(server.address).await;
    let b = Client::stationary(server.address).await;
    let c = Client::stationary(server.address).await;
    a.wait(|o| o.entities.len() == 2).await;
    let mut movement = login::Encoder::new(0x1e);
    for v in [8_f64, 64., 8.] {
        movement.raw(&v.to_be_bytes());
    }
    movement.byte(1);
    a.sequence(vec![movement.finish(), vec![0x21, 1], vec![1, 2]])
        .await;
    b.wait(|o| o.health == Some(14.) && o.velocities > 0).await;
    c.wait(|o| o.health == Some(19.) && o.velocities > 0).await;
    a.wait(|o| {
        o.sweeps > 0
            && o.sounds
                .contains_key("minecraft:entity.player.attack.sweep")
    })
    .await;
    assert_eq!(a.observe().health, Some(20.));
    a.stop().await;
    b.stop().await;
    c.stop().await;
    let (s, n) = server.stop().await;
    assert_eq!(s.combat_hits, 2);
    assert_eq!(n.protocol_errors, 0);
    assert_eq!(n.active, 0);
}

#[tokio::test]
async fn pvp_sprint_cancellation_ignores_key_intent_then_allows_falling_critical() {
    let server = Server::configured(1, false, true).await;
    let a = Client::stationary(server.address).await;
    let b = Client::stationary(server.address).await;
    a.wait(|o| o.entities.len() == 1).await;
    fn movement(y: f64) -> Vec<u8> {
        let mut e = login::Encoder::new(0x1e);
        for v in [8_f64, y, 8.] {
            e.raw(&v.to_be_bytes());
        }
        e.byte(0);
        e.finish()
    }
    a.sequence(vec![
        vec![0x2a, 1, 1, 0],
        movement(65.2),
        movement(65.1),
        vec![0x2b, 64],
        vec![1, 2],
    ])
    .await;
    a.wait(|o| {
        o.sounds
            .contains_key("minecraft:entity.player.attack.knockback")
    })
    .await;
    b.wait(|o| o.health == Some(14.)).await;
    tokio::time::sleep(Duration::from_millis(660)).await;
    a.sequence(vec![
        movement(65.2),
        movement(65.1),
        vec![0x2b, 64],
        vec![1, 2],
    ])
    .await;
    a.wait(|o| o.sounds.contains_key("minecraft:entity.player.attack.crit"))
        .await;
    b.wait(|o| o.health == Some(5.) && o.crits > 0).await;
    assert_eq!(
        a.observe().sounds["minecraft:entity.player.attack.knockback"],
        1
    );
    a.stop().await;
    b.stop().await;
    let (s, n) = server.stop().await;
    assert_eq!(s.active_replicas, 0);
    assert_eq!(n.protocol_errors, 0);
}

#[tokio::test]
async fn pvp_landing_before_next_position_uses_grounded_knockback_on_wire() {
    let server = Server::configured(1, false, true).await;
    let a = Client::stationary(server.address).await;
    let b = Client::stationary(server.address).await;
    a.wait(|o| o.entities.len() == 1).await;
    let mut movement = login::Encoder::new(0x1e);
    for v in [8_f64, 64.05, 8.] {
        movement.raw(&v.to_be_bytes());
    }
    movement.byte(0);
    b.sequence(vec![
        movement.finish(),
        vec![0x29, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    ])
    .await;
    a.wait(|o| o.equipped.get(&2) == Some(&[0, 1045])).await;
    tokio::time::sleep(Duration::from_millis(110)).await;
    a.send(vec![1, 2]).await;
    b.wait(|o| o.health == Some(14.) && o.velocities > 0).await;
    let y = b.observe().last_velocity[1];
    assert!((y - 0.36075).abs() < 0.0001, "vertical impulse {y}");
    a.stop().await;
    b.stop().await;
    let (s, n) = server.stop().await;
    assert_eq!(s.active_replicas, 0);
    assert_eq!(n.protocol_errors, 0);
}
fn terrain_fixture() -> Arc<smolmc_world::terrain::ImportedTerrain> {
    use smolmc_world::terrain::*;
    use std::collections::BTreeMap;
    let bounds = ImportBounds {
        min: [-16, 48, -16],
        max: [48, 96, 48],
    };
    let mut chunks = BTreeMap::new();
    for pos in bounds.chunks() {
        let mut sections: Vec<Option<Section>> = (0..24).map(|_| None).collect();
        sections[7] = Some(Section {
            blocks: Packed::singleton(1, 4096),
            biomes: Packed::singleton(0, 64),
            sky: None,
            block_light: None,
        });
        chunks.insert(
            pos,
            Arc::new(TerrainChunk {
                pos,
                sections: sections.into_boxed_slice(),
                light_sections: BTreeMap::new(),
                bytes: 512,
            }),
        );
    }
    let mut base = ImportedTerrain {
        bounds,
        chunks,
        bytes: 8192,
        input_bytes: 0,
        clipped_blocks: 0,
        source_files: vec![],
        removed_palette_entries: BTreeMap::new(),
    };
    smolmc_world::lighting::relight_base(&mut base).unwrap();
    Arc::new(base)
}

pub(super) async fn terrain_with_edits(
    edits: Vec<([i32; 3], Material)>,
) -> smolmc_world::collision::TerrainSnapshot {
    let base = terrain_fixture();
    let service = Service::with_terrain_instances(
        1,
        WorldProfile::builder(),
        Arc::clone(&base),
        [8.5, 64.0, 8.5],
    )
    .unwrap();
    let world = service.default_world().unwrap();
    service.worlds.edit_terrain(world, edits).await.unwrap();
    let membership = service.worlds.attach(1, world).unwrap();
    let overlay = membership.terrain.borrow().clone();
    smolmc_world::collision::TerrainSnapshot { base, overlay }
}

#[tokio::test]
async fn restored_imported_blocks_are_replayed_only_to_the_saved_world() {
    let root = std::env::temp_dir().join(format!("smc-checkpoint-{}", std::process::id()));
    let source = root.join("source");
    std::fs::create_dir_all(&source).unwrap();
    let directory = root.join("checkpoint");
    let base = terrain_fixture();
    let new_service = || {
        Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            Arc::clone(&base),
            [8., 64., 8.],
        )
        .unwrap()
    };
    let mut first = new_service();
    let (store, initial) =
        crate::world_save::WorldSave::open(&mut first, &source, &directory).unwrap();
    assert_eq!(initial, 0);
    let first_world = first.default_world().unwrap();
    let pos = [10, 64, 8];
    first
        .edit_terrain(first_world, vec![(pos, Material::Stone)])
        .await
        .unwrap();
    let before = first.worlds.terrain_snapshot(first_world).unwrap();
    let store = Arc::new(store);
    assert_eq!(store.checkpoint(&first).await.unwrap().edits, 1);
    drop(store);
    first.shutdown().await.unwrap();

    let mut restarted = new_service();
    let (_store, restored) =
        crate::world_save::WorldSave::open(&mut restarted, &source, &directory).unwrap();
    assert_eq!(restored, 1);
    let restart_world = restarted.default_world().unwrap();
    let after = restarted.worlds.terrain_snapshot(restart_world).unwrap();
    assert!(after.light_sections().next().is_some());
    assert!(before.light_sections().eq(after.light_sections()));

    let server = Server::serve_service(Arc::new(restarted), 2, false).await;
    let saved = Client::stationary(server.address).await;
    let sibling = Client::stationary(server.address).await;
    saved
        .wait(|o| o.blocks.get(&pos) == Some(&Material::Stone.state()))
        .await;
    assert!(!sibling.observe().blocks.contains_key(&pos));
    assert!(!saved.stop().await.server_closed);
    assert!(!sibling.stop().await.server_closed);
    let (sessions, network) = server.stop().await;
    assert_eq!((sessions.active_replicas, network.protocol_errors), (0, 0));
    std::fs::remove_dir_all(root).unwrap();
}

fn item_click(revision: i32, slot: i16, button: u8, kind: i32) -> Vec<u8> {
    menu_click(0, revision, slot, button, kind)
}
fn menu_click(window: i32, revision: i32, slot: i16, button: u8, kind: i32) -> Vec<u8> {
    let mut p = login::Encoder::new(0x12);
    p.varint(window);
    p.varint(revision);
    p.raw(&slot.to_be_bytes());
    p.byte(button);
    p.varint(kind);
    p.varint(0);
    p.boolean(false);
    p.finish()
}

fn place_recipe(window: i32, recipe: i32, max: bool) -> Vec<u8> {
    let mut packet = login::Encoder::new(0x27);
    packet.varint(window);
    packet.varint(recipe);
    packet.boolean(max);
    packet.finish()
}
fn item_dig(action: i32, pos: [i32; 3], sequence: i32) -> Vec<u8> {
    let mut p = login::Encoder::new(0x29);
    p.varint(action);
    p.raw(&play::pack_block_pos(pos).to_be_bytes());
    p.byte(1);
    p.varint(sequence);
    p.finish()
}
fn item_place(pos: [i32; 3], sequence: i32) -> Vec<u8> {
    let mut p = login::Encoder::new(0x42);
    p.varint(0);
    p.raw(&play::pack_block_pos(pos).to_be_bytes());
    p.varint(1);
    for v in [0.5f32, 1., 0.5] {
        p.raw(&v.to_be_bytes());
    }
    p.boolean(false);
    p.boolean(false);
    p.varint(sequence);
    p.finish()
}

#[tokio::test]
async fn furnace_resumes_a_saved_batch_and_delivers_each_output_once() {
    use crate::{
        gameplay::{InventoryPolicy, ItemConfig},
        world_save::WorldSave,
    };
    use wire::pvp::Item;
    let root = std::env::temp_dir().join(format!("smc-furnace-{}", std::process::id()));
    let source = root.join("source");
    std::fs::create_dir_all(&source).unwrap();
    let directory = root.join("checkpoint");
    let position = [10, 64, 8];
    let base = terrain_fixture();
    let fresh = || {
        let service = Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            Arc::clone(&base),
            [8., 64., 8.],
        )
        .unwrap();
        service
            .configure_items(ItemConfig {
                policy: InventoryPolicy::ItemsKeep,
                ..Default::default()
            })
            .unwrap();
        service
    };
    let log = |count| Item::named("minecraft:oak_log", count).unwrap();
    let charcoal = Item::named("minecraft:charcoal", 1).unwrap();
    let mut service = fresh();
    service.configure_crafting(true).unwrap();
    let (store, _) =
        WorldSave::open_with_containers(&mut service, &source, &directory, None, Some(position))
            .unwrap();
    let store = Arc::new(store);
    let server = Server::serve_service(Arc::new(service), 1, false).await;
    assert!(
        server
            .service
            .edit_terrain(server.worlds[0], vec![(position, Material::Air)])
            .await
            .is_err()
    );
    let player = Client::stationary(server.address).await;
    let peer = Client::stationary(server.address).await;
    player.send(item_place(position, 1)).await;
    player
        .wait(|o| o.menu_type == 14 && o.menu_stacks.len() == 39 && o.menu_properties[3] == 200)
        .await;
    peer.send(item_place(position, 1)).await;
    peer.wait(|o| {
        o.system_messages
            .iter()
            .any(|msg| msg.contains("The furnace is in use"))
    })
    .await;
    assert!(peer.observe().menu.is_none());
    let window = player.observe().menu.unwrap();
    player
        .send(menu_click(window, player.observe().menu_revision, 37, 0, 1))
        .await;
    player.wait(|o| o.menu_stacks[0] == log(4)).await;
    player
        .send(menu_click(window, player.observe().menu_revision, 33, 0, 1))
        .await;
    player
        .wait(|o| o.menu_properties[2] >= 5 && o.menu_properties[1] == 300)
        .await;
    player
        .wait(|o| o.blocks.get(&position) == Some(&crate::furnace::LIT_STATE))
        .await;
    peer.wait(|o| o.blocks.get(&position) == Some(&crate::furnace::LIT_STATE))
        .await;
    assert_eq!(player.observe().menu_stacks[1], Item::Empty);
    store.checkpoint(&server.service).await.unwrap();
    assert!(
        std::fs::read(directory.join("world.smol"))
            .unwrap()
            .starts_with(b"SMOLWS04")
    );
    assert!(!player.stop().await.server_closed);
    assert!(!peer.stop().await.server_closed);
    server.stop().await;
    drop(store);

    let mut service = fresh();
    assert!(WorldSave::open(&mut service, &source, &directory).is_err());
    let (store, _) =
        WorldSave::open_with_containers(&mut service, &source, &directory, None, Some(position))
            .unwrap();
    let store = Arc::new(store);
    let server = Server::serve_service(Arc::new(service), 1, false).await;
    let player = Client::stationary(server.address).await;
    assert_eq!(player.observe().stacks[43], Item::Empty);
    player
        .wait(|o| o.blocks.get(&position) == Some(&crate::furnace::LIT_STATE))
        .await;
    player.send(item_place(position, 1)).await;
    player
        .wait(|o| o.menu_properties[2] >= 5 && o.menu_stacks[0] == log(4))
        .await;
    let window = player.observe().menu.unwrap();
    timeout(Duration::from_secs(12), async {
        while player.observe().menu_stacks[2] != charcoal {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    let revision = player.observe().menu_revision;
    player
        .sequence(vec![
            menu_click(window, revision, 2, 0, 1),
            menu_click(window, revision, 2, 0, 1),
        ])
        .await;
    player
        .wait(|o| {
            o.menu_stacks[0] == log(3)
                && o.menu_stacks[2] == Item::Empty
                && o.menu_stacks[38] == charcoal
        })
        .await;
    let mut close = login::Encoder::new(0x13);
    close.varint(window);
    player
        .sequence(vec![
            close.finish(),
            vec![0x36, 0, 1],
            item_dig(0, position, 2),
        ])
        .await;
    player
        .wait(|o| {
            o.mining_hits
                .iter()
                .any(|&(pos, face, sound)| pos == position && face == 1 && sound)
        })
        .await;
    assert!(
        player
            .observe()
            .mining_hits
            .iter()
            .any(|&(_, _, sound)| !sound)
    );
    player.send(item_dig(2, position, 3)).await;
    player.wait(|o| o.block_acks.contains(&3)).await;
    let stopped = player.observe().mining_hits.len();
    tokio::time::sleep(Duration::from_millis(160)).await;
    assert_eq!(player.observe().mining_hits.len(), stopped);
    player.send(item_dig(0, position, 4)).await;
    player.wait(|o| o.mining_hits.len() >= stopped + 16).await;
    player.send(item_dig(3, position, 5)).await;
    player
        .wait(|o| {
            o.blocks.get(&position) == Some(&0)
                && o.items.values().any(|&item| item == Item::Furnace)
                && o.items.values().any(|&item| item == log(3))
                && o.stacks[37].damage() == 1
        })
        .await;
    let on_break = player.observe();
    assert!(!on_break.stacks.contains(&Item::Furnace));
    assert!(!on_break.stacks.contains(&log(3)));
    for (&id, &item) in &on_break.items {
        if item == Item::Furnace || item == log(3) {
            let [x, y, z] = on_break.item_positions[&id];
            assert!((x - 10.5).abs() < 1. && (y - 64.5).abs() < 1. && (z - 8.5).abs() < 1.);
        }
    }
    assert!(!player.stop().await.server_closed);
    let player = Client::stationary(server.address).await;
    player
        .wait(|o| o.items.values().any(|&item| item == Item::Furnace))
        .await;
    let mut movement = login::Encoder::new(0x1e);
    for value in [10.5f64, 64., 8.5] {
        movement.raw(&value.to_be_bytes());
    }
    movement.byte(1);
    player.send(movement.finish()).await;
    // The second synthetic account already has its four starter logs.
    player
        .wait(|o| {
            o.stacks.contains(&Item::Furnace) && o.stacks.contains(&log(7)) && o.items.is_empty()
        })
        .await;
    let slot = player.observe().stacks[36..45]
        .iter()
        .position(|&item| item == Item::Furnace)
        .unwrap();
    let relocated = [12, 64, 8];
    player
        .sequence(vec![vec![0x36, 0, slot as u8], item_place([12, 63, 8], 6)])
        .await;
    player
        .wait(|o| {
            o.blocks.get(&relocated) == Some(&Material::Furnace.state())
                && !o.stacks.contains(&Item::Furnace)
        })
        .await;
    store.checkpoint(&server.service).await.unwrap();
    assert!(!player.stop().await.server_closed);
    let (_, network) = server.stop().await;
    assert_eq!(network.protocol_errors, 0);
    drop(store);
    let mut service = fresh();
    let (_store, _) =
        WorldSave::open_with_containers(&mut service, &source, &directory, None, Some(position))
            .unwrap();
    let restored_furnaces = service
        .worlds
        .furnaces(service.default_world().unwrap())
        .unwrap();
    assert!(restored_furnaces.contains(relocated));
    assert!(!restored_furnaces.contains(position));
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn personal_crafting_and_recipe_book_work_without_a_starter_table() {
    use crate::{
        gameplay::{InventoryPolicy, ItemConfig},
        world_save::WorldSave,
    };
    use wire::pvp::Item;

    let root = std::env::temp_dir().join(format!("smc-recipe-book-{}", std::process::id()));
    let source = root.join("source");
    std::fs::create_dir_all(&source).unwrap();
    let directory = root.join("checkpoint");
    let base = terrain_fixture();
    let fresh = || {
        let mut service = Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            Arc::clone(&base),
            [8., 64., 8.],
        )
        .unwrap();
        service
            .configure_items(ItemConfig {
                policy: InventoryPolicy::ItemsKeep,
                ..Default::default()
            })
            .unwrap();
        service.configure_crafting(true).unwrap();
        let (store, _) =
            WorldSave::open_with_chest(&mut service, &source, &directory, Some([12, 64, 8]))
                .unwrap();
        (Arc::new(service), Arc::new(store))
    };
    let log = |count| Item::named("minecraft:oak_log", count).unwrap();
    let planks = |count| Item::named("minecraft:oak_planks", count).unwrap();
    let table = Item::named("minecraft:crafting_table", 1).unwrap();
    let position = [10, 64, 8];
    let (service, store) = fresh();
    let server = Server::serve_service(service, 1, false).await;
    let player = Client::stationary(server.address).await;
    player
        .wait(|o| o.recipe_count == Some(73) && o.stacks.get(43) == Some(&log(4)))
        .await;
    assert!(!player.observe().stacks.contains(&table));
    player
        .sequence(vec![
            vec![0x2f, 0, 1, 0],
            vec![0x30, 0],
            place_recipe(0, 2, false),
        ])
        .await;
    player.wait(|o| o.recipe_ghost_window == Some(0)).await;
    assert_eq!(player.observe().stacks[43], log(4));

    player
        .send(item_click(player.observe().revision, 43, 0, 0))
        .await;
    player.wait(|o| o.cursor == log(4)).await;
    player
        .send(item_click(player.observe().revision, 4, 1, 0))
        .await;
    player
        .wait(|o| o.stacks[4] == log(1) && o.stacks[0] == planks(4))
        .await;
    player
        .send(item_click(player.observe().revision, 43, 0, 0))
        .await;
    player
        .wait(|o| o.cursor == Item::Empty && o.stacks[43] == log(3))
        .await;
    let before = player.observe().revision;
    player
        .sequence(vec![
            item_click(before, 0, 0, 1),
            item_click(before, 0, 0, 1),
        ])
        .await;
    player
        .wait(|o| o.stacks[39] == planks(5) && o.stacks[0] == Item::Empty)
        .await;

    player.send(place_recipe(0, 2, false)).await;
    player
        .wait(|o| o.stacks[0] == table && o.stacks[1..5] == [planks(1); 4])
        .await;
    player
        .send(item_click(player.observe().revision, 0, 0, 1))
        .await;
    player
        .wait(|o| o.stacks[44] == table && o.stacks[0] == Item::Empty)
        .await;
    // Account for the live action rate limit between the inventory and table phases.
    tokio::time::sleep(Duration::from_millis(200)).await;
    player
        .sequence(vec![
            vec![0x13, 0],
            vec![0x36, 0, 8],
            item_place([10, 63, 8], 1),
        ])
        .await;
    player
        .wait(|o| o.blocks.get(&position) == Some(&Material::CraftingTable.state()))
        .await;
    player.send(item_place(position, 2)).await;
    player
        .wait(|o| o.menu_type == 12 && o.menu_stacks.len() == 46)
        .await;
    let window = player.observe().menu.unwrap();
    player
        .sequence(vec![
            place_recipe(0, 0, true),
            place_recipe(window, 0, true),
        ])
        .await;
    player
        .wait(|o| o.menu_stacks.first() == Some(&planks(4)) && o.menu_stacks[1] == log(3))
        .await;
    let mut close = login::Encoder::new(0x13);
    close.varint(window);
    player
        .sequence(vec![close.finish(), place_recipe(0, 0, true)])
        .await;
    player
        .wait(|o| o.stacks[0] == planks(4) && o.stacks[1] == log(3))
        .await;
    store.checkpoint(&server.service).await.unwrap();
    assert!(!player.stop().await.server_closed);
    server.stop().await;
    drop(store);

    let (service, store) = fresh();
    let server = Server::serve_service(service, 1, false).await;
    let player = Client::stationary(server.address).await;
    player
        .wait(|o| o.stacks.first() == Some(&planks(4)) && o.stacks[1] == log(3))
        .await;
    player
        .send(item_click(player.observe().revision, 0, 0, 1))
        .await;
    player
        .wait(|o| o.stacks[0] == Item::Empty && o.stacks[39] == planks(13))
        .await;
    store.checkpoint(&server.service).await.unwrap();
    assert!(
        std::fs::read(directory.join("world.smol"))
            .unwrap()
            .starts_with(b"SMOLWS02")
    );
    assert!(!player.stop().await.server_closed);
    let (_, network) = server.stop().await;
    assert_eq!(network.protocol_errors, 0);
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn manual_crafting_preserves_grid_across_restart_without_duplicating_output() {
    use crate::{
        gameplay::{InventoryPolicy, ItemConfig},
        world_save::WorldSave,
    };
    use wire::pvp::Item;

    let root = std::env::temp_dir().join(format!("smc-crafting-{}", std::process::id()));
    let source = root.join("source");
    std::fs::create_dir_all(&source).unwrap();
    let directory = root.join("checkpoint");
    let base = terrain_fixture();
    let fresh = || {
        let mut service = Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            Arc::clone(&base),
            [8., 64., 8.],
        )
        .unwrap();
        service
            .configure_items(ItemConfig {
                policy: InventoryPolicy::ItemsKeep,
                ..Default::default()
            })
            .unwrap();
        service.configure_crafting(true).unwrap();
        service
    };
    let chest = [12, 64, 8];
    let table = [10, 64, 8];
    let mut first = fresh();
    let (store, _) =
        WorldSave::open_with_chest(&mut first, &source, &directory, Some(chest)).unwrap();
    let store = Arc::new(store);
    let server = Server::serve_service(Arc::new(first), 1, false).await;
    server
        .service
        .edit_terrain(server.worlds[0], vec![(table, Material::CraftingTable)])
        .await
        .unwrap();
    let player = Client::stationary(server.address).await;
    let peer = Client::stationary(server.address).await;
    player.send(item_place(table, 2)).await;
    player
        .wait(|o| o.menu_type == 12 && o.menu_stacks.len() == 46)
        .await;
    peer.send(item_place(table, 1)).await;
    peer.wait(|o| o.menu_type == 12 && o.menu_stacks.len() == 46)
        .await;

    let log = |count| Item::named("minecraft:oak_log", count).unwrap();
    let planks = |count| Item::named("minecraft:oak_planks", count).unwrap();
    let current = player.observe();
    let window = current.menu.unwrap();
    player
        .send(menu_click(window, current.menu_revision, 44, 0, 0))
        .await;
    player.wait(|o| o.menu_cursor == log(4)).await;
    player
        .send(menu_click(window, player.observe().menu_revision, 9, 1, 0))
        .await;
    player
        .wait(|o| o.menu_cursor == log(3) && o.menu_stacks[0] == planks(4))
        .await;
    assert_eq!(peer.observe().menu_stacks[0], Item::Empty);
    player
        .send(menu_click(window, player.observe().menu_revision, 44, 0, 0))
        .await;
    player
        .wait(|o| o.menu_cursor == Item::Empty && o.menu_stacks[44] == log(3))
        .await;
    let before = player.observe().menu_revision;
    player.send(menu_click(window, before, 0, 0, 0)).await;
    player
        .wait(|o| o.menu_cursor == planks(4) && o.menu_stacks[0] == Item::Empty)
        .await;
    player.send(menu_click(window, before, 0, 0, 0)).await;
    player
        .send(menu_click(window, player.observe().menu_revision, 43, 0, 0))
        .await;
    player
        .wait(|o| o.menu_cursor == Item::Empty && o.menu_stacks[43] == planks(4))
        .await;
    player
        .send(menu_click(window, player.observe().menu_revision, 44, 0, 0))
        .await;
    player.wait(|o| o.menu_cursor == log(3)).await;
    player
        .send(menu_click(window, player.observe().menu_revision, 1, 1, 0))
        .await;
    player
        .wait(|o| {
            o.menu_stacks[0] == planks(4) && o.menu_stacks[1] == log(1) && o.menu_cursor == log(2)
        })
        .await;
    store.checkpoint(&server.service).await.unwrap();
    let file = directory.join("world.smol");
    assert!(std::fs::read(&file).unwrap().starts_with(b"SMOLWS03"));
    assert!(!player.stop().await.server_closed);
    assert!(!peer.stop().await.server_closed);
    server.stop().await;
    drop(store);

    let mut next = fresh();
    let (store, _) =
        WorldSave::open_with_chest(&mut next, &source, &directory, Some(chest)).unwrap();
    let store = Arc::new(store);
    let server = Server::serve_service(Arc::new(next), 1, false).await;
    let player = Client::stationary(server.address).await;
    assert_eq!(player.observe().stacks[42], planks(4));
    assert_eq!(player.observe().cursor, log(2));
    player.send(item_place(table, 1)).await;
    player
        .wait(|o| o.menu_stacks.first() == Some(&planks(4)) && o.menu_stacks[1] == log(1))
        .await;
    let current = player.observe();
    let window = current.menu.unwrap();
    player
        .send(menu_click(window, current.menu_revision, 0, 0, 0))
        .await;
    player
        .send(menu_click(window, current.menu_revision, 44, 0, 0))
        .await;
    player
        .wait(|o| o.menu_cursor == Item::Empty && o.menu_stacks[44] == log(2))
        .await;
    player
        .send(menu_click(window, player.observe().menu_revision, 0, 0, 1))
        .await;
    player
        .wait(|o| {
            o.menu_stacks[0] == Item::Empty
                && o.menu_stacks
                    .iter()
                    .filter(|s| s.id() == planks(1).id())
                    .map(|s| usize::from(s.count()))
                    .sum::<usize>()
                    == 9
        })
        .await;
    server
        .service
        .edit_terrain(server.worlds[0], vec![(table, Material::Air)])
        .await
        .unwrap();
    player.wait(|o| o.menu.is_none()).await;
    store.checkpoint(&server.service).await.unwrap();
    assert!(std::fs::read(file).unwrap().starts_with(b"SMOLWS02"));
    assert!(!player.stop().await.server_closed);
    let (sessions, network) = server.stop().await;
    assert_eq!((sessions.active_replicas, network.protocol_errors), (0, 0));
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn storage_chest_and_live_inventories_restart_together() {
    use crate::{
        gameplay::{InventoryPolicy, ItemConfig},
        world_save::WorldSave,
    };
    use wire::pvp::Item;
    let root = std::env::temp_dir().join(format!("smc-storage-{}", std::process::id()));
    let source = root.join("source");
    std::fs::create_dir_all(&source).unwrap();
    let directory = root.join("checkpoint");
    let base = terrain_fixture();
    let fresh = || {
        let service = Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            Arc::clone(&base),
            [8., 64., 8.],
        )
        .unwrap();
        service
            .configure_items(ItemConfig {
                policy: InventoryPolicy::ItemsKeep,
                ..Default::default()
            })
            .unwrap();
        service
    };
    let chest = [10, 64, 8];
    let mined = [9, 64, 8];
    let mut first = fresh();
    let (store, initial) =
        WorldSave::open_with_chest(&mut first, &source, &directory, Some(chest)).unwrap();
    let store = Arc::new(store);
    assert_eq!(initial, 0);
    let world = first.default_world().unwrap();
    assert_eq!(first.reset_world(world), Err(WorldError::FeatureDisabled));
    assert_eq!(
        first
            .edit_terrain(world, vec![(chest, Material::Air)])
            .await,
        Err(WorldError::FeatureDisabled)
    );
    first
        .edit_terrain(world, vec![(mined, Material::Stone)])
        .await
        .unwrap();
    let server = Server::serve_service(Arc::new(first), 1, false).await;
    let a = Client::stationary(server.address).await;
    let b = Client::stationary(server.address).await;
    a.send(vec![0x36, 0, 1]).await;
    a.send(item_dig(0, mined, 1)).await;
    a.wait(|o| o.block_acks.contains(&1)).await;
    tokio::time::sleep(Duration::from_millis(450)).await;
    a.send(item_dig(3, mined, 2)).await;
    a.wait(|o| o.stacks[37].damage() == 1).await;
    a.send(item_place(chest, 3)).await;
    a.wait(|o| o.menu_stacks.len() == 63).await;
    b.wait(|o| o.chest_lids == [true] && o.sounds.contains_key("minecraft:block.chest.open"))
        .await;
    b.send(item_place(chest, 1)).await;
    b.wait(|o| {
        o.system_messages
            .iter()
            .any(|s| s.contains("chest is in use"))
    })
    .await;
    assert!(b.observe().menu.is_none());
    let before = a.observe();
    let window = before.menu.unwrap();
    a.send(menu_click(window, before.menu_revision, 55, 0, 1))
        .await;
    a.wait(|o| o.menu_stacks[0].damage() == 1 && o.menu_stacks[55] == Item::Empty)
        .await;
    // Replaying an earlier non-negative revision still executes (matching vanilla
    // handleContainerClick pipelined stateId behavior) and triggers full resync.
    a.send(menu_click(window, before.menu_revision, 54, 0, 1))
        .await;
    a.wait(|o| o.menu_stacks[1] == Item::IronSword && o.menu_stacks[54] == Item::Empty)
        .await;
    a.send(menu_click(window, before.menu_revision, 1, 1, 1))
        .await;
    a.wait(|o| o.menu_stacks[1] == Item::Empty && o.menu_stacks[62] == Item::IronSword)
        .await;
    let revision = a.observe().menu_revision;
    a.send(menu_click(window, revision, 27, 0, 0)).await;
    a.wait(|o| o.menu_cursor == Item::DiamondSword).await;
    let snapshot = a.observe();
    assert_eq!(snapshot.menu_stacks[62], Item::IronSword);
    assert_eq!(snapshot.menu_stacks[1], Item::Empty);
    assert_eq!(store.checkpoint(&server.service).await.unwrap().edits, 1);
    assert!(!b.stop().await.server_closed);
    assert!(!a.stop().await.server_closed);
    server.stop().await;
    drop(store);

    let mut wrong = fresh();
    assert!(
        WorldSave::open_with_chest(&mut wrong, &source, &directory, Some([11, 64, 8])).is_err()
    );
    assert!(WorldSave::open(&mut wrong, &source, &directory).is_err());
    let mut restored = fresh();
    let (_store, edits) =
        WorldSave::open_with_chest(&mut restored, &source, &directory, Some(chest)).unwrap();
    assert_eq!(edits, 1);
    let server = Server::serve_service(Arc::new(restored), 1, false).await;
    let a = Client::stationary(server.address).await;
    let b = Client::stationary(server.address).await;
    assert_eq!(a.observe().stacks[37], Item::Empty);
    assert_eq!(a.observe().stacks[9], Item::Empty);
    assert_eq!(a.observe().cursor, Item::DiamondSword);
    assert_eq!(b.observe().stacks[37], Item::IronPickaxe);
    b.send(item_place(chest, 1)).await;
    b.wait(|o| o.menu_stacks.first().is_some_and(|s| s.damage() == 1))
        .await;
    let current = b.observe();
    let window = current.menu.unwrap();
    b.send(menu_click(window, current.menu_revision, 0, 0, 1))
        .await;
    b.wait(|o| o.menu_stacks[0] == Item::Empty && o.menu_stacks.iter().any(|s| s.damage() == 1))
        .await;
    let mut close = login::Encoder::new(0x13);
    close.varint(window);
    b.send(close.finish()).await;
    b.wait(|o| o.stacks.iter().any(|s| s.damage() == 1)).await;
    a.wait(|o| {
        o.chest_lids == [true, false] && o.sounds.contains_key("minecraft:block.chest.close")
    })
    .await;
    assert!(!b.stop().await.server_closed);
    a.send(item_place(chest, 1)).await;
    a.wait(|o| o.menu_stacks.len() == 63 && o.menu_stacks[0] == Item::Empty)
        .await;
    assert!(!a.stop().await.server_closed);
    let (sessions, network) = server.stop().await;
    assert_eq!((sessions.active_replicas, network.protocol_errors), (0, 0));
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn placement_replaces_short_and_double_grass_but_keeps_solid_grass_blocks() {
    let service = Arc::new(
        Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            terrain_fixture(),
            [8., 64., 8.],
        )
        .unwrap(),
    );
    service
        .configure_pvp(gameplay::Config {
            enabled: true,
            spawn: [8., 64., 8.],
        })
        .unwrap();
    service
        .configure_items(gameplay::ItemConfig {
            policy: gameplay::InventoryPolicy::ItemsKeep,
            ..Default::default()
        })
        .unwrap();
    let server = Server::serve_service(service, 1, false).await;
    let short = Material::parse("minecraft:short_grass", None).unwrap();
    let lower = Material::parse("minecraft:tall_grass", Some("half=lower")).unwrap();
    let upper = Material::parse("minecraft:tall_grass", Some("half=upper")).unwrap();
    let solid = Material::parse("minecraft:grass_block", Some("snowy=false")).unwrap();
    server
        .service
        .worlds
        .edit_terrain(
            server.worlds[0],
            vec![
                ([10, 64, 8], short),
                ([12, 64, 8], lower),
                ([12, 65, 8], upper),
                ([10, 63, 10], solid),
            ],
        )
        .await
        .unwrap();
    let a = Client::stationary(server.address).await;
    for (seq, selected, pos) in [
        (1, 2, [10, 64, 8]),
        (2, 3, [12, 64, 8]),
        (3, 4, [10, 63, 10]),
    ] {
        a.send(vec![0x36, 0, selected]).await;
        a.send(item_place(pos, seq)).await;
        a.wait(|o| o.block_acks.contains(&seq) && o.stacks[36 + selected as usize].count() == 0)
            .await;
    }
    assert_eq!(
        server
            .service
            .read_blocks(
                server.worlds[0],
                &[
                    [10, 64, 8],
                    [10, 65, 8],
                    [12, 64, 8],
                    [12, 65, 8],
                    [10, 63, 10],
                    [10, 64, 10]
                ]
            )
            .unwrap(),
        vec![
            Material::Stone,
            Material::Air,
            Material::parse("minecraft:oak_planks", None).unwrap(),
            Material::Air,
            solid,
            Material::parse("minecraft:cobblestone", None).unwrap()
        ]
    );
    a.stop().await;
    let (_, n) = server.stop().await;
    assert_eq!(n.protocol_errors, 0);
}
#[tokio::test]
async fn pipelined_placement_mining_early_finish_and_armor_clicks_reconcile() {
    let service = Arc::new(
        Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            terrain_fixture(),
            [8., 64., 8.],
        )
        .unwrap(),
    );
    service
        .configure_pvp(gameplay::Config {
            enabled: true,
            spawn: [8., 64., 8.],
        })
        .unwrap();
    service
        .configure_items(gameplay::ItemConfig {
            policy: gameplay::InventoryPolicy::ItemsKeep,
            ..Default::default()
        })
        .unwrap();
    let server = Server::serve_service(service, 1, false).await;
    server
        .service
        .worlds
        .edit_terrain(server.worlds[0], vec![([11, 64, 8], Material::Stone)])
        .await
        .unwrap();
    let a = Client::stationary(server.address).await;
    let b = Client::stationary(server.address).await;
    a.sequence(vec![
        vec![0x36, 0, 2],
        item_place([10, 63, 8], 1),
        vec![0x36, 0, 1],
        item_dig(0, [10, 64, 8], 2),
        item_dig(3, [10, 64, 8], 3),
    ])
    .await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    a.send(item_dig(0, [11, 64, 8], 4)).await;
    tokio::time::sleep(Duration::from_millis(450)).await;
    a.send(item_dig(3, [11, 64, 8], 5)).await;
    a.wait(|o| {
        o.block_acks.contains(&3)
            && o.stacks[37].damage() == 2
            && o.stacks[38].count() == 0
            && o.blocks.get(&[10, 64, 8]) == Some(&0)
            && o.blocks.get(&[11, 64, 8]) == Some(&0)
    })
    .await;
    b.wait(|o| o.blocks.get(&[10, 64, 8]) == Some(&0) && !o.items.is_empty())
        .await;
    a.send(item_click(a.observe().revision, 14, 0, 1)).await;
    a.wait(|o| {
        o.stacks[5].id()
            == wire::pvp::Item::named("minecraft:iron_helmet", 1)
                .unwrap()
                .id()
    })
    .await;
    let revision = a.observe().revision;
    a.sequence(vec![
        item_click(revision, 5, 0, 0),
        item_click(revision, 26, 0, 0),
    ])
    .await;
    a.wait(|o| {
        o.stacks[5] == wire::pvp::Item::Empty
            && o.stacks[26].id()
                == wire::pvp::Item::named("minecraft:iron_helmet", 1)
                    .unwrap()
                    .id()
    })
    .await;
    // Independent players submit in the same lighting window: both are retried,
    // each placement consumes one block, and neither request is silently lost.
    a.sequence(vec![vec![0x36, 0, 3], item_place([11, 63, 8], 6)])
        .await;
    b.sequence(vec![vec![0x36, 0, 3], item_place([12, 63, 8], 1)])
        .await;
    a.wait(|o| o.block_acks.contains(&6) && o.stacks[39].count() == 0)
        .await;
    b.wait(|o| o.block_acks.contains(&1) && o.stacks[39].count() == 0)
        .await;
    assert_eq!(
        server
            .service
            .read_blocks(server.worlds[0], &[[11, 64, 8], [12, 64, 8]])
            .unwrap(),
        vec![Material::parse("minecraft:oak_planks", None).unwrap(); 2]
    );
    a.stop().await;
    b.stop().await;
    let (s, n) = server.stop().await;
    assert_eq!(s.slow_viewers, 0);
    assert_eq!(n.protocol_errors, 0);
    assert_eq!(n.task_failures, 0);
}
#[tokio::test]
async fn items_encrypted_mining_drop_pickup_equipment_armor_durability_and_isolation() {
    items_scenario(false).await;
}
#[tokio::test]
#[ignore = "requires compiled Java SDK; explicit item snapshot integration"]
async fn items_java_sdk_snapshots() {
    items_scenario(true).await;
}
async fn items_scenario(with_java: bool) {
    let service = Arc::new(
        Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            terrain_fixture(),
            [8., 64., 8.],
        )
        .unwrap(),
    );
    service
        .configure_pvp(gameplay::Config {
            enabled: true,
            spawn: [8., 64., 8.],
        })
        .unwrap();
    service
        .configure_items(gameplay::ItemConfig {
            policy: gameplay::InventoryPolicy::ItemsKeep,
            ..Default::default()
        })
        .unwrap();
    let directory = std::env::temp_dir().join(format!("smc-items-java-{}", std::process::id()));
    let bridge = with_java.then(|| {
        crate::java_bridge_fixture::Bridge::start(
            Arc::clone(&service),
            &directory,
            crate::java_bridge_fixture::Access::Observe,
        )
        .unwrap()
    });
    let server = Server::serve_service(service, 2, false).await;
    // Exposed stone at head height lets both clients view an item before pickup.
    server
        .service
        .worlds
        .edit_terrain(server.worlds[0], vec![([10, 64, 8], Material::Stone)])
        .await
        .unwrap();
    let a = Client::stationary(server.address).await;
    let isolated = Client::stationary(server.address).await;
    let b = Client::stationary(server.address).await;
    a.wait(|o| o.entities.contains_key(&3)).await;
    b.wait(|o| o.entities.contains_key(&1)).await;
    a.send(vec![0x36, 0, 1]).await;
    a.send(item_dig(0, [10, 64, 8], 1)).await;
    a.wait(|o| o.block_acks.contains(&1)).await;
    tokio::time::sleep(Duration::from_millis(450)).await;
    a.send(item_dig(3, [10, 64, 8], 2)).await;
    a.wait(|o| o.stacks[37].damage() == 1 && !o.items.is_empty())
        .await;
    b.wait(|o| !o.items.is_empty()).await;
    assert!(isolated.observe().items.is_empty());
    assert_eq!(
        a.observe().items.values().next().unwrap().id(),
        wire::pvp::Item::named("minecraft:cobblestone", 1)
            .unwrap()
            .id()
    );
    // Move to the item under ordinary movement validation, without trusted pickup.
    tokio::time::sleep(Duration::from_millis(600)).await;
    let mut p = login::Encoder::new(0x1e);
    for v in [9.3f64, 64., 8.] {
        p.raw(&v.to_be_bytes());
    }
    p.byte(1);
    a.send(p.finish()).await;
    a.wait(|o| o.pickups >= 1 && o.items.is_empty()).await;
    assert_eq!(
        a.observe()
            .stacks
            .iter()
            .filter(|s| s.id()
                == wire::pvp::Item::named("minecraft:cobblestone", 1)
                    .unwrap()
                    .id())
            .map(|s| s.count() as u32)
            .sum::<u32>(),
        2
    );
    // Equip iron helmet through a real shift click, and observe it on the peer.
    a.send(item_click(a.observe().revision, 14, 0, 1)).await;
    b.wait(|o| {
        o.armor.get(&1).is_some_and(|a| {
            a[3] == wire::pvp::Item::named("minecraft:iron_helmet", 1)
                .unwrap()
                .id()
        })
    })
    .await;
    a.send(vec![0x36, 0, 0]).await;
    b.send(vec![0x36, 0, 0]).await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    b.send(vec![1, 1]).await;
    a.wait(|o| o.health.is_some_and(|h| h < 20.) && o.stacks[5].damage() > 0)
        .await;
    b.wait(|o| o.stacks[36].damage() == 1).await;
    assert!(a.observe().health.unwrap() > 14.); // helmet mitigation, same six raw damage
    if with_java {
        let mut java = std::process::Command::new("java")
            .args(["-Xmx64m", "-ea", "-cp"])
            .arg(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/java/classes"))
            .arg("dev.smolmc.ItemsIntegration")
            .arg(&directory)
            .spawn()
            .unwrap();
        let status = timeout(Duration::from_secs(15), async {
            loop {
                if let Some(status) = java.try_wait().unwrap() {
                    break status;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        assert!(status.success());
    }
    // Q drops the authoritative sword and preserves its component state.
    let mut drop = login::Encoder::new(0x29);
    drop.varint(5);
    drop.raw(&0u64.to_be_bytes());
    drop.byte(0);
    drop.varint(0);
    a.send(drop.finish()).await;
    a.wait(|o| o.stacks[36] == wire::pvp::Item::Empty && !o.items.is_empty())
        .await;
    b.wait(|o| !o.items.is_empty()).await;
    assert!(isolated.observe().items.is_empty());
    a.stop().await;
    b.stop().await;
    isolated.stop().await;
    // Closing fixture sockets does not await the server's membership leases.
    // Reset remains correctly rejected until those sessions have left.
    timeout(Duration::from_secs(2), async {
        while !server.service.worlds.empty() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let fresh = server.service.reset_world(server.worlds[0]).unwrap();
    assert_eq!(
        server.service.read_blocks(fresh, &[[10, 64, 8]]).unwrap(),
        vec![Material::Air]
    );
    server.service.destroy_world(fresh).unwrap();
    if let Some(bridge) = bridge {
        bridge.shutdown().await.unwrap();
    }
    let (s, n) = server.stop().await;
    assert_eq!(s.active_replicas, 0);
    assert_eq!(n.active, 0);
    assert_eq!(n.protocol_errors, 0);
    assert_eq!(n.task_failures, 0);
    assert_eq!(s.slow_viewers, 0);
}
#[tokio::test]
async fn terrain_encrypted_build_collision_isolation_reset_and_readonly() {
    let service = Arc::new(
        Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            terrain_fixture(),
            [8., 64., 8.],
        )
        .unwrap(),
    );
    service
        .configure_pvp(gameplay::Config {
            enabled: true,
            spawn: [8., 64., 8.],
        })
        .unwrap();
    let server = Server::serve_service(service, 2, false).await;
    let a = Client::stationary(server.address).await;
    let isolated = Client::stationary(server.address).await;
    let b = Client::stationary(server.address).await;
    assert_eq!(a.observe().inventory[37], 1047);
    a.send(vec![0x36, 0, 2]).await;
    let mut place = login::Encoder::new(0x42);
    place.varint(0);
    place.raw(&play::pack_block_pos([10, 63, 8]).to_be_bytes());
    place.varint(1);
    for v in [0.5f32, 1., 0.5] {
        place.raw(&v.to_be_bytes());
    }
    place.boolean(false);
    place.boolean(false);
    place.varint(1);
    a.send(place.finish()).await;
    a.wait(|o| o.block_acks.contains(&1)).await;
    b.wait(|o| o.blocks.get(&[10, 64, 8]) == Some(&1)).await;
    assert!(!isolated.observe().blocks.contains_key(&[10, 64, 8]));
    assert_eq!(
        server
            .service
            .read_blocks(server.worlds[0], &[[10, 64, 8]])
            .unwrap(),
        vec![Material::Stone]
    );
    let teleports = a.observe().teleports;
    let mut movement = login::Encoder::new(0x1e);
    for v in [11f64, 64., 8.] {
        movement.raw(&v.to_be_bytes());
    }
    movement.byte(1);
    a.send(movement.finish()).await;
    a.wait(|o| o.teleports > teleports).await;
    assert!(a.observe().position[0] <= 9.70001);
    a.send(vec![0x36, 0, 1]).await;
    let mut dig = login::Encoder::new(0x29);
    dig.varint(0);
    dig.raw(&play::pack_block_pos([10, 64, 8]).to_be_bytes());
    dig.byte(1);
    dig.varint(2);
    a.send(dig.finish()).await;
    a.wait(|o| o.block_acks.contains(&2)).await;
    tokio::time::sleep(Duration::from_millis(450)).await;
    let mut finish = login::Encoder::new(0x29);
    finish.varint(3);
    finish.raw(&play::pack_block_pos([10, 64, 8]).to_be_bytes());
    finish.byte(1);
    finish.varint(3);
    a.send(finish.finish()).await;
    b.wait(|o| o.blocks.get(&[10, 64, 8]) == Some(&0)).await;

    a.send(vec![0x36, 0, 1]).await;
    for sequence in 10..55 {
        let mut dig = login::Encoder::new(0x29);
        dig.varint(0);
        dig.raw(&play::pack_block_pos([10, 63, 8]).to_be_bytes());
        dig.byte(1);
        dig.varint(sequence);
        a.sequence(vec![vec![0x2e], dig.finish()]).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    a.wait(|o| o.block_acks.contains(&54)).await;
    let teleports = a.observe().teleports;
    let mut fall = login::Encoder::new(0x1e);
    for v in [9f64, -61., 8.] {
        fall.raw(&v.to_be_bytes());
    }
    fall.byte(0);
    a.send(fall.finish()).await;
    a.wait(|o| o.teleports > teleports).await;
    assert_eq!(a.observe().position, [8., 64., 8.]);
    tokio::time::sleep(Duration::from_millis(50)).await;
    let ro = server
        .service
        .create_world_with_profile(WorldProfile::read_only())
        .unwrap();
    server.service.switch_player(1, ro).unwrap();
    a.wait(|o| o.teleports > teleports + 1).await;
    let mut dig = login::Encoder::new(0x29);
    dig.varint(0);
    dig.raw(&play::pack_block_pos([9, 63, 8]).to_be_bytes());
    dig.byte(1);
    dig.varint(3);
    a.send(dig.finish()).await;
    a.wait(|o| o.block_acks.contains(&3)).await;
    assert_eq!(
        server.service.read_blocks(ro, &[[9, 63, 8]]).unwrap(),
        vec![Material::Stone]
    );
    a.stop().await;
    b.stop().await;
    isolated.stop().await;
    tokio::time::timeout(Duration::from_secs(5), async {
        while !server.service.worlds.empty() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    server
        .service
        .edit_terrain(server.worlds[1], vec![([8, 64, 8], Material::Stone)])
        .await
        .unwrap();
    let reconnect = Client::stationary(server.address).await;
    assert_eq!(reconnect.observe().position, [8.5, 65., 8.5]);
    reconnect.stop().await;
    tokio::time::timeout(Duration::from_secs(5), async {
        while !server.service.worlds.empty() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let old = server.worlds[0];
    let new = server.service.reset_world(old).unwrap();
    assert_eq!(
        server.service.read_blocks(new, &[[10, 64, 8]]).unwrap(),
        vec![Material::Air]
    );
    assert!(server.service.read_blocks(old, &[[10, 64, 8]]).is_err());
    println!("terrain_timing={}", crate::perf::snapshot());
    let (s, n) = server.stop().await;
    assert_eq!(s.active_replicas, 0);
    assert_eq!(n.active, 0);
    assert_eq!(n.frame_bytes_retained, 0);
}
#[tokio::test]
async fn terrain_cow_lighting_atomic_edits_reset_pending_and_bounded_failure() {
    let service = Service::with_terrain_instances(
        1,
        WorldProfile::builder(),
        terrain_fixture(),
        [8., 64., 8.],
    )
    .unwrap();
    let a = service.default_world().unwrap();
    let b = service.clone_world(a).unwrap();
    service
        .edit_terrain(a, vec![([0, 64, 0], Material::Stone)])
        .await
        .unwrap();
    assert_eq!(
        service.read_blocks(a, &[[0, 64, 0]]).unwrap(),
        vec![Material::Stone]
    );
    assert_eq!(
        service.read_blocks(b, &[[0, 64, 0]]).unwrap(),
        vec![Material::Air]
    );
    let original = service.worlds.terrain_snapshot(a).unwrap();
    assert!(original.light_sections().count() > 0);
    let clone = service.clone_world(a).unwrap();
    assert!(original.same_snapshot(&service.worlds.terrain_snapshot(clone).unwrap()));
    service
        .edit_terrain(clone, vec![([0, 64, 0], Material::Air)])
        .await
        .unwrap();
    assert!(original.same_snapshot(&service.worlds.terrain_snapshot(a).unwrap()));
    let snapshot = smolmc_world::collision::TerrainSnapshot {
        base: Arc::clone(service.imported_terrain().unwrap()),
        overlay: service.worlds.terrain_snapshot(a).unwrap(),
    };
    assert_eq!(snapshot.safe_spawn([0.5, 64., 0.5]).unwrap()[1], 65.);
    drop(snapshot);
    let current = service.reset_world(clone).unwrap();
    assert_eq!(
        service
            .worlds
            .terrain_snapshot(current)
            .unwrap()
            .light_sections()
            .count(),
        0
    );
    let (tx, rx) = oneshot::channel();
    service
        .worlds
        .submit_terrain(
            b,
            vec![([1, 64, 1], Material::Stone)],
            false,
            None,
            crate::worlds::lighting::Reply::Control(tx),
        )
        .unwrap();
    let fresh = service.reset_world(b).unwrap();
    assert!(rx.await.unwrap().is_err());
    assert_eq!(
        service.read_blocks(fresh, &[[1, 64, 1]]).unwrap(),
        vec![Material::Air]
    );
    let snapshot = service.worlds.terrain_snapshot(a).unwrap();
    assert!(
        service
            .edit_terrain(a, vec![([10000, 64, 0], Material::Stone)])
            .await
            .is_err()
    );
    assert!(snapshot.same_snapshot(&service.worlds.terrain_snapshot(a).unwrap()));
    service.destroy_world(a).unwrap();
    service.destroy_world(current).unwrap();
    service.destroy_world(fresh).unwrap();
    drop(original);
    drop(snapshot);
    assert_eq!(service.worlds.memory().charged_bytes, 0);
    service.shutdown().await.unwrap();
}
#[tokio::test]
async fn imported_falling_contact_does_not_become_sweep_before_landing() {
    let now = Instant::now();
    let mut g = gameplay::State::new(now, [8., 65., 8.]);
    g.terrain = Some(smolmc_world::collision::TerrainSnapshot {
        base: terrain_fixture(),
        overlay: Default::default(),
    });
    g.fall_distance = 0.75;
    g.velocity = [0., -0.4, 0.];
    let pose = presence::EntitySnapshot {
        position: [8., 64.25, 8.],
        rotation: [0.; 2],
        on_ground: false,
        crouching: false,
        sprinting: false,
    };
    g.pose(pose, now);
    g.fall_distance = 0.75;
    g.advance_motion(now + Duration::from_millis(50));
    assert!(!g.motion_state().2);
    assert_eq!(
        g.classify(pose, now + Duration::from_secs(1)),
        gameplay::AttackKind::Critical
    );
}
#[tokio::test]
#[ignore = "requires compiled Java SDK; imported terrain control integration"]
async fn terrain_java_sdk_controls_imported_worlds() {
    let service = Arc::new(
        Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            terrain_fixture(),
            [8., 64., 8.],
        )
        .unwrap(),
    );
    let directory = std::env::temp_dir().join(format!("smc-terrain-java-{}", std::process::id()));
    let bridge = crate::java_bridge_fixture::Bridge::start(
        Arc::clone(&service),
        &directory,
        crate::java_bridge_fixture::Access::Control,
    )
    .unwrap();
    let mut child = std::process::Command::new("java")
        .arg("-ea")
        .arg("-cp")
        .arg(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/java/classes"))
        .arg("dev.smolmc.TerrainIntegration")
        .arg(&directory)
        .spawn()
        .unwrap();
    let code = timeout(Duration::from_secs(20), async {
        loop {
            if let Some(code) = child.try_wait().unwrap() {
                break code;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert!(code.success());
    bridge.shutdown().await.unwrap();
    service.shutdown().await.unwrap();
}

fn write_synthetic_region(world: &std::path::Path) -> PathBuf {
    fn tag(kind: u8, name: &str, payload: &[u8]) -> Vec<u8> {
        let mut out = vec![kind];
        out.extend((name.len() as u16).to_be_bytes());
        out.extend(name.as_bytes());
        out.extend(payload);
        out
    }
    fn nbt_str(text: &str) -> Vec<u8> {
        let mut out = (text.len() as u16).to_be_bytes().to_vec();
        out.extend(text.as_bytes());
        out
    }
    fn palette(kind: u8, value: &[u8]) -> Vec<u8> {
        let mut payload = vec![kind];
        payload.extend(1i32.to_be_bytes());
        payload.extend(value);
        let mut out = tag(9, "palette", &payload);
        out.push(0);
        out
    }
    let mut section = Vec::new();
    section.extend(tag(1, "Y", &[3]));
    let mut name = tag(8, "Name", &nbt_str("minecraft:stone"));
    name.push(0);
    section.extend(tag(10, "block_states", &palette(10, &name)));
    section.extend(tag(10, "biomes", &palette(8, &nbt_str("minecraft:plains"))));
    section.push(0);
    let mut chunk = vec![0x0a, 0, 0];
    chunk.extend(tag(3, "DataVersion", &5023i32.to_be_bytes()));
    chunk.extend(tag(3, "xPos", &[0; 4]));
    chunk.extend(tag(3, "zPos", &[0; 4]));
    chunk.extend(tag(8, "Status", &nbt_str("minecraft:full")));
    let mut sections_payload = vec![10];
    sections_payload.extend(1i32.to_be_bytes());
    sections_payload.extend(section);
    chunk.extend(tag(9, "sections", &sections_payload));
    chunk.push(0);
    let mut body = ((chunk.len() + 1) as u32).to_be_bytes().to_vec();
    body.push(3);
    body.extend(chunk);
    while !body.len().is_multiple_of(4096) {
        body.push(0);
    }
    let mut mca = vec![0u8; 8192];
    mca[..4].copy_from_slice(&[0, 0, 2, 1]);
    mca.extend(body);
    let region = world.join("region/r.0.0.mca");
    std::fs::create_dir_all(region.parent().unwrap()).unwrap();
    std::fs::write(&region, mca).unwrap();
    region
}

#[tokio::test]
async fn craftable_independent_furnaces_light_relocate_and_survive_v5_checkpoint() {
    use crate::{
        gameplay::{InventoryPolicy, ItemConfig},
        world_save::WorldSave,
    };
    use wire::pvp::Item;

    let root = std::env::temp_dir().join(format!("smc-multi-furnace-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let source = root.join("source");
    let region = write_synthetic_region(&source);
    let source_digest = openssl::sha::sha256(&std::fs::read(&region).unwrap());
    let directory = root.join("checkpoint");
    let bounds = ImportBounds {
        min: [0, 48, 0],
        max: [16, 96, 16],
    };
    let fresh = |per_world: usize| {
        let mut service = Service::import_instances(
            1,
            WorldProfile::builder(),
            &source,
            bounds,
            Some([8.5, 64., 8.5]),
            false,
        )
        .unwrap();
        service
            .configure_items(ItemConfig {
                policy: InventoryPolicy::ItemsKeep,
                per_world,
                ..Default::default()
            })
            .unwrap();
        service.configure_crafting(true).unwrap();
        let (store, _) =
            WorldSave::open_with_containers(&mut service, &source, &directory, None, None).unwrap();
        (Arc::new(service), Arc::new(store))
    };

    let log = |count| Item::named("minecraft:oak_log", count).unwrap();
    let planks = |count| Item::named("minecraft:oak_planks", count).unwrap();
    let cobble = |count| Item::named("minecraft:cobblestone", count).unwrap();
    let stick = |count| Item::named("minecraft:stick", count).unwrap();
    let table_item = Item::named("minecraft:crafting_table", 1).unwrap();
    let furnace_item = |count| Item::new(Item::Furnace.id(), count, 0).unwrap();

    let (service, store) = fresh(1024);
    let server = Server::serve_service(service, 1, false).await;
    let a = Client::stationary(server.address).await;
    let b = Client::stationary(server.address).await;
    let c = Client::stationary(server.address).await;
    a.wait(|o| o.recipe_count == Some(73) && o.stacks[43] == log(4))
        .await;

    // Player A crafts planks -> sticks + crafting table in 2x2 personal grid.
    a.send(place_recipe(0, 0, false)).await; // 1 log -> 4 planks
    a.wait(|o| o.stacks[1] == log(1) && o.stacks[0] == planks(4))
        .await;
    a.send(item_click(a.observe().revision, 0, 0, 1)).await;
    a.wait(|o| o.stacks[0] == Item::Empty && o.stacks[39] == planks(5))
        .await;
    a.send(place_recipe(0, 2, false)).await; // 4 planks -> table
    a.wait(|o| o.stacks[0] == table_item).await;
    a.send(item_click(a.observe().revision, 0, 0, 1)).await;
    a.wait(|o| o.stacks[0] == Item::Empty && o.stacks.contains(&table_item))
        .await;
    a.send(place_recipe(0, 0, false)).await; // 1 log -> 4 planks
    a.wait(|o| o.stacks[0] == planks(4)).await;
    a.send(item_click(a.observe().revision, 0, 0, 1)).await;
    a.wait(|o| o.stacks[0] == Item::Empty && o.stacks[39] == planks(5))
        .await;
    a.send(place_recipe(0, 1, false)).await; // 2 planks -> 4 sticks
    a.wait(|o| o.stacks[0] == stick(4)).await;
    a.send(item_click(a.observe().revision, 0, 0, 1)).await;
    a.wait(|o| o.stacks[0] == Item::Empty && o.stacks.contains(&stick(4)))
        .await;
    let table_hotbar = a.observe().stacks[36..45]
        .iter()
        .position(|&s| s == table_item)
        .unwrap();
    let table_pos = [8, 64, 6];
    a.sequence(vec![
        vec![0x13, 0],
        vec![0x36, 0, table_hotbar as u8],
        item_place([8, 63, 6], 1),
    ])
    .await;
    a.wait(|o| o.blocks.get(&table_pos) == Some(&Material::CraftingTable.state()))
        .await;

    // Place 16 stone blocks within reach of [8.5, 64, 8.5], mine them, and pick up cobblestone.
    let mut stone_quarry = Vec::new();
    for y in [65, 64] {
        for x in 7..=10 {
            for z in 10..=11 {
                stone_quarry.push(([x, y, z], Material::Stone));
            }
        }
    }
    server
        .service
        .edit_terrain(server.worlds[0], stone_quarry.clone())
        .await
        .unwrap();
    a.wait(|o| {
        stone_quarry
            .iter()
            .all(|(p, m)| o.blocks.get(p) == Some(&m.state()))
    })
    .await;
    a.send(vec![0x36, 0, 1]).await;
    for (idx, (pos, _)) in stone_quarry.into_iter().enumerate() {
        let seq = 100 + (idx as i32) * 2;
        a.send(item_dig(0, pos, seq)).await;
        a.wait(|o| o.block_acks.contains(&seq)).await;
        tokio::time::sleep(Duration::from_millis(260)).await;
        a.send(item_dig(3, pos, seq + 1)).await;
        a.wait(|o| o.blocks.get(&pos) == Some(&0)).await;
    }
    tokio::time::sleep(Duration::from_millis(550)).await;
    for spot in [
        [7.5f64, 64., 10.5],
        [9.5, 64., 10.5],
        [7.5, 64., 11.5],
        [9.5, 64., 11.5],
    ] {
        let mut move_pkt = login::Encoder::new(0x1e);
        for v in spot {
            move_pkt.raw(&v.to_be_bytes());
        }
        move_pkt.byte(1);
        a.send(move_pkt.finish()).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    a.wait(|o| {
        o.stacks
            .iter()
            .filter(|s| s.id() == cobble(1).id())
            .map(|s| usize::from(s.count()))
            .sum::<usize>()
            >= 16
    })
    .await;
    let mut move_back = login::Encoder::new(0x1e);
    for v in [8.5f64, 64., 8.5] {
        move_back.raw(&v.to_be_bytes());
    }
    move_back.byte(1);
    a.send(move_back.finish()).await;
    tokio::time::sleep(Duration::from_millis(100)).await;

    // Craft 2 furnaces at the crafting table using recipe book ID 6 (max=true).
    a.send(item_place(table_pos, 200)).await;
    a.wait(|o| o.menu_type == 12 && o.menu_stacks.len() == 46)
        .await;
    let win = a.observe().menu.unwrap();
    a.send(place_recipe(win, 6, true)).await;
    a.wait(|o| o.menu_stacks[0] == furnace_item(1) && o.menu_stacks[1].count() >= 2)
        .await;
    a.send(menu_click(win, a.observe().menu_revision, 0, 0, 1))
        .await;
    a.wait(|o| o.menu_stacks[0] == Item::Empty && o.menu_stacks.contains(&furnace_item(2)))
        .await;
    let mut close = login::Encoder::new(0x13);
    close.varint(win);
    a.send(close.finish()).await;
    tokio::time::sleep(Duration::from_millis(100)).await;

    // Place two furnaces at f1=[11, 64, 8] and f2=[6, 64, 8].
    let f1 = [11, 64, 8];
    let f2 = [6, 64, 8];
    let f_hotbar = a.observe().stacks[36..45]
        .iter()
        .position(|&s| s.id() == Item::Furnace.id())
        .unwrap();
    a.sequence(vec![
        vec![0x36, 0, f_hotbar as u8],
        item_place([11, 63, 8], 201),
    ])
    .await;
    a.wait(|o| o.blocks.get(&f1) == Some(&Material::Furnace.state()))
        .await;
    a.send(item_place([6, 63, 8], 202)).await;
    a.wait(|o| o.blocks.get(&f2) == Some(&Material::Furnace.state()))
        .await;

    // Concurrent viewers: A opens f1 and B opens f2 simultaneously; C is denied on f1.
    a.send(item_place(f1, 203)).await;
    b.send(item_place(f2, 10)).await;
    a.wait(|o| o.menu_type == 14 && o.menu_stacks.len() == 39)
        .await;
    b.wait(|o| o.menu_type == 14 && o.menu_stacks.len() == 39)
        .await;
    c.send(item_place(f1, 10)).await;
    c.wait(|o| {
        o.system_messages
            .iter()
            .any(|msg| msg.contains("The furnace is in use"))
    })
    .await;

    // Ignite f1 (1 log + 1 stick -> burn_total=100 ticks = 5s) and f2 (1 log + 1+1 log -> burn_total=300 ticks x2 = 30s).
    let win_a = a.observe().menu.unwrap();
    let log_slot_a = a.observe().menu_stacks[3..]
        .iter()
        .position(|&s| s.id() == log(1).id())
        .unwrap()
        + 3;
    let stick_slot_a = a.observe().menu_stacks[3..]
        .iter()
        .position(|&s| s.id() == stick(1).id())
        .unwrap()
        + 3;
    a.send(menu_click(
        win_a,
        a.observe().menu_revision,
        log_slot_a as i16,
        0,
        0,
    ))
    .await;
    a.wait(|o| o.menu_cursor.id() == log(1).id()).await;
    a.send(menu_click(win_a, a.observe().menu_revision, 0, 1, 0))
        .await;
    a.wait(|o| o.menu_stacks[0] == log(1)).await;
    a.send(menu_click(
        win_a,
        a.observe().menu_revision,
        log_slot_a as i16,
        0,
        0,
    ))
    .await;
    a.wait(|o| o.menu_cursor == Item::Empty).await;
    a.send(menu_click(
        win_a,
        a.observe().menu_revision,
        stick_slot_a as i16,
        0,
        0,
    ))
    .await;
    a.wait(|o| o.menu_cursor == stick(4)).await;
    a.send(menu_click(win_a, a.observe().menu_revision, 1, 1, 0))
        .await;
    a.wait(|o| o.menu_cursor == stick(3)).await;
    a.send(menu_click(
        win_a,
        a.observe().menu_revision,
        stick_slot_a as i16,
        0,
        0,
    ))
    .await;
    a.wait(|o| o.menu_cursor == Item::Empty).await;

    let win_b = b.observe().menu.unwrap();
    let log_slot_b = b.observe().menu_stacks[3..]
        .iter()
        .position(|&s| s.id() == log(1).id())
        .unwrap()
        + 3;
    b.send(menu_click(
        win_b,
        b.observe().menu_revision,
        log_slot_b as i16,
        0,
        0,
    ))
    .await;
    b.wait(|o| o.menu_cursor == log(4)).await;
    b.send(menu_click(win_b, b.observe().menu_revision, 0, 1, 0))
        .await;
    b.wait(|o| o.menu_stacks[0] == log(1) && o.menu_cursor == log(3))
        .await;
    b.send(menu_click(win_b, b.observe().menu_revision, 1, 1, 0))
        .await;
    b.wait(|o| o.menu_cursor == log(2)).await;
    b.send(menu_click(win_b, b.observe().menu_revision, 1, 1, 0))
        .await;
    b.wait(|o| o.menu_stacks[1] == log(1) && o.menu_cursor == log(1))
        .await;
    b.send(menu_click(
        win_b,
        b.observe().menu_revision,
        log_slot_b as i16,
        0,
        0,
    ))
    .await;
    b.wait(|o| o.menu_cursor == Item::Empty).await;

    // Both furnaces turn lit and propagate exact block light.
    a.wait(|o| {
        o.blocks.get(&f1) == Some(&crate::furnace::LIT_STATE)
            && o.blocks.get(&f2) == Some(&crate::furnace::LIT_STATE)
            && o.block_light_at([12, 64, 8]) == 12
            && o.block_light_at([7, 64, 8]) == 12
            && o.block_light_at([8, 64, 8]) == 11
    })
    .await;
    c.wait(|o| {
        o.block_light_at([12, 64, 8]) == 12
            && o.block_light_at([7, 64, 8]) == 12
            && o.block_light_at([8, 64, 8]) == 11
    })
    .await;

    // Close both menus so furnaces can also be inspected/modified later.
    let mut close_a = login::Encoder::new(0x13);
    close_a.varint(win_a);
    let mut close_b = login::Encoder::new(0x13);
    close_b.varint(win_b);
    a.send(close_a.finish()).await;
    b.send(close_b.finish()).await;

    // Wait for f1's 1-stick burn (5s) to extinguish while f2 stays lit -> [10, 64, 8] drops from 12 to 9 and [12, 64, 8] drops from 12 to 5!
    timeout(Duration::from_secs(8), async {
        while a.observe().blocks.get(&f1) == Some(&crate::furnace::LIT_STATE)
            || a.observe().block_light_at([12, 64, 8]) != 5
            || a.observe().block_light_at([10, 64, 8]) != 9
        {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        a.observe().blocks.get(&f1),
        Some(&Material::Furnace.state())
    );
    assert_eq!(
        a.observe().blocks.get(&f2),
        Some(&crate::furnace::LIT_STATE)
    );
    assert_eq!(a.observe().block_light_at([7, 64, 8]), 12);

    // Place opaque stone wall at [7, 64, 8] next to lit f2 -> [8, 64, 8] shadows from 11 down to 9; break wall -> returns to 11.
    a.sequence(vec![vec![0x36, 0, 2], item_place([7, 63, 8], 210)])
        .await;
    a.wait(|o| o.blocks.get(&[7, 64, 8]) == Some(&Material::Stone.state()))
        .await;
    a.wait(|o| o.block_light_at([7, 64, 8]) == 0 && o.block_light_at([8, 64, 8]) == 9)
        .await;
    a.send(vec![0x36, 0, 1]).await;
    a.send(item_dig(0, [7, 64, 8], 211)).await;
    a.wait(|o| o.block_acks.contains(&211)).await;
    tokio::time::sleep(Duration::from_millis(260)).await;
    a.send(item_dig(3, [7, 64, 8], 212)).await;
    a.wait(|o| o.blocks.get(&[7, 64, 8]) == Some(&0) && o.block_light_at([8, 64, 8]) == 11)
        .await;

    // Save V5 checkpoint while f2 is burning and f1 is unlit; verify source region unchanged.
    store.checkpoint(&server.service).await.unwrap();
    assert!(
        std::fs::read(directory.join("world.smol"))
            .unwrap()
            .starts_with(b"SMOLWS05")
    );
    assert_eq!(
        openssl::sha::sha256(&std::fs::read(&region).unwrap()),
        source_digest
    );
    assert!(!a.stop().await.server_closed);
    assert!(!b.stop().await.server_closed);
    assert!(!c.stop().await.server_closed);
    server.stop().await;
    drop(store);

    // Test drop-budget failure on f2 (per_world = 1 cannot reserve f2 + its input/fuel drops).
    let (service, _store) = fresh(1);
    let server = Server::serve_service(service, 1, false).await;
    let player = Client::stationary(server.address).await;
    player
        .wait(|o| {
            o.blocks.get(&f1) == Some(&Material::Furnace.state())
                && o.blocks.get(&f2) == Some(&crate::furnace::LIT_STATE)
                && o.block_light_at([7, 64, 8]) == 12
        })
        .await;
    player.send(vec![0x36, 0, 1]).await;
    player.send(item_dig(0, f2, 1)).await;
    player.wait(|o| o.block_acks.contains(&1)).await;
    tokio::time::sleep(Duration::from_millis(750)).await;
    player.send(item_dig(3, f2, 2)).await;
    player
        .wait(|o| {
            o.system_messages
                .iter()
                .any(|m| m.contains("Too many dropped items"))
        })
        .await;
    assert_eq!(
        player.observe().blocks.get(&f2),
        Some(&crate::furnace::LIT_STATE)
    );
    assert!(!player.stop().await.server_closed);
    server.stop().await;
    drop(_store);

    // Restart with full drop budget, break both furnaces, verify block light clears to 0 and overlay block_light_sections == 0.
    let (service, store) = fresh(1024);
    let server = Server::serve_service(service, 1, false).await;
    let player = Client::stationary(server.address).await;
    player
        .wait(|o| o.blocks.get(&f2) == Some(&crate::furnace::LIT_STATE))
        .await;
    player.send(vec![0x36, 0, 1]).await;
    for (idx, pos) in [f1, f2].into_iter().enumerate() {
        let seq = (idx as i32 + 1) * 10;
        player.send(item_dig(0, pos, seq)).await;
        player.wait(|o| o.block_acks.contains(&seq)).await;
        tokio::time::sleep(Duration::from_millis(750)).await;
        player.send(item_dig(3, pos, seq + 1)).await;
        player.wait(|o| o.blocks.get(&pos) == Some(&0)).await;
    }
    player
        .wait(|o| o.block_light_at([7, 64, 8]) == 0 && o.block_light_at([12, 64, 8]) == 0)
        .await;
    let overlay = server
        .service
        .worlds
        .terrain_snapshot(server.worlds[0])
        .unwrap();
    assert_eq!(overlay.block_light_sections().count(), 0);
    drop(overlay);

    // Pick up and relocate both furnaces, save V5 checkpoint, and verify restore.
    tokio::time::sleep(Duration::from_millis(550)).await;
    for x in [11.5f64, 6.5f64, 8.5f64] {
        let mut p = login::Encoder::new(0x1e);
        for v in [x, 64., 8.5] {
            p.raw(&v.to_be_bytes());
        }
        p.byte(1);
        player.send(p.finish()).await;
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
    player
        .wait(|o| {
            o.stacks
                .iter()
                .filter(|s| s.id() == Item::Furnace.id())
                .map(|s| usize::from(s.count()))
                .sum::<usize>()
                >= 2
        })
        .await;
    let f_slot = player.observe().stacks[36..45]
        .iter()
        .position(|&s| s.id() == Item::Furnace.id())
        .unwrap();
    let new_f1 = [10, 64, 9];
    let new_f2 = [6, 64, 9];
    player
        .sequence(vec![
            vec![0x36, 0, f_slot as u8],
            item_place([10, 63, 9], 30),
            item_place([6, 63, 9], 31),
        ])
        .await;
    player
        .wait(|o| {
            o.blocks.get(&new_f1) == Some(&Material::Furnace.state())
                && o.blocks.get(&new_f2) == Some(&Material::Furnace.state())
        })
        .await;
    store.checkpoint(&server.service).await.unwrap();
    assert!(!player.stop().await.server_closed);
    let (_, n) = server.stop().await;
    assert_eq!(n.protocol_errors, 0);
    drop(store);

    let (service, _store) = fresh(1024);
    let world = service.default_world().unwrap();
    let furnaces = service.worlds.furnaces(world).unwrap();
    assert!(furnaces.contains(new_f1) && furnaces.contains(new_f2));
    assert!(!furnaces.contains(f1) && !furnaces.contains(f2));
    service.shutdown().await.unwrap();
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn v4_single_furnace_checkpoint_restores_block_light_and_upgrades_to_v5() {
    use crate::{
        gameplay::{InventoryPolicy, ItemConfig},
        world_save::WorldSave,
    };
    use wire::pvp::Item;

    let root = std::env::temp_dir().join(format!("smc-v4-upgrade-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let source = root.join("source");
    std::fs::create_dir_all(&source).unwrap();
    let directory = root.join("checkpoint");
    let origin = [10, 64, 8];
    let base = terrain_fixture();
    let fresh = |with_crafting: bool| {
        let mut service = Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            Arc::clone(&base),
            [8.5, 64., 8.5],
        )
        .unwrap();
        service
            .configure_items(ItemConfig {
                policy: InventoryPolicy::ItemsKeep,
                ..Default::default()
            })
            .unwrap();
        service.configure_crafting(with_crafting).unwrap();
        let (store, _) =
            WorldSave::open_with_containers(&mut service, &source, &directory, None, Some(origin))
                .unwrap();
        (Arc::new(service), Arc::new(store))
    };

    // Start in V4 single-furnace mode, ignite the furnace, and checkpoint (SMOLWS04).
    let log = |count| Item::named("minecraft:oak_log", count).unwrap();
    let (service, store) = fresh(true);
    let server = Server::serve_service(service, 1, false).await;
    let a = Client::stationary(server.address).await;
    a.send(item_place(origin, 1)).await;
    a.wait(|o| o.menu_type == 14 && o.menu_stacks.len() == 39)
        .await;
    let win = a.observe().menu.unwrap();
    a.send(menu_click(win, a.observe().menu_revision, 37, 0, 1))
        .await;
    a.wait(|o| o.menu_stacks[0] == log(4)).await;
    a.send(menu_click(win, a.observe().menu_revision, 33, 0, 1))
        .await;
    a.wait(|o| o.blocks.get(&origin) == Some(&crate::furnace::LIT_STATE))
        .await;
    store.checkpoint(&server.service).await.unwrap();
    let v4_bytes = std::fs::read(directory.join("world.smol")).unwrap();
    assert!(v4_bytes.starts_with(b"SMOLWS04"));
    let v4_backup = directory.join("world.smol.v4");
    std::fs::write(&v4_backup, &v4_bytes).unwrap();
    assert!(!a.stop().await.server_closed);
    server.stop().await;
    drop(store);

    // Restart from V4 and verify block light is active immediately on join.
    let (service, store) = fresh(true);
    let server = Server::serve_service(service, 1, false).await;
    let b = Client::stationary(server.address).await;
    b.wait(|o| {
        o.blocks.get(&origin) == Some(&crate::furnace::LIT_STATE)
            && o.block_light_at([11, 64, 8]) == 12
    })
    .await;

    // Add a second furnace via crafting table -> checkpoint upgrades to SMOLWS05.
    let mut additions = vec![([8, 64, 6], Material::CraftingTable)];
    let mut quarry = Vec::new();
    for x in 7..=10 {
        for z in 10..=11 {
            quarry.push([x, 64, z]);
            additions.push(([x, 64, z], Material::Stone));
        }
    }
    server
        .service
        .edit_terrain(server.worlds[0], additions)
        .await
        .unwrap();
    b.wait(|o| {
        quarry
            .iter()
            .all(|p| o.blocks.get(p) == Some(&Material::Stone.state()))
    })
    .await;
    b.send(vec![0x36, 0, 1]).await;
    for (idx, pos) in quarry.into_iter().enumerate() {
        let seq = 10 + (idx as i32) * 2;
        b.send(item_dig(0, pos, seq)).await;
        b.wait(|o| o.block_acks.contains(&seq)).await;
        tokio::time::sleep(Duration::from_millis(260)).await;
        b.send(item_dig(3, pos, seq + 1)).await;
        b.wait(|o| o.blocks.get(&pos) == Some(&0)).await;
    }
    tokio::time::sleep(Duration::from_millis(550)).await;
    for spot in [
        [7.5f64, 64., 10.5],
        [9.5, 64., 10.5],
        [7.5, 64., 11.5],
        [9.5, 64., 11.5],
    ] {
        let mut p = login::Encoder::new(0x1e);
        for v in spot {
            p.raw(&v.to_be_bytes());
        }
        p.byte(1);
        b.send(p.finish()).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    b.wait(|o| o.stacks.iter().any(|s| s.id() == 62 && s.count() >= 8))
        .await;
    let mut p = login::Encoder::new(0x1e);
    for v in [8.5f64, 64., 8.5] {
        p.raw(&v.to_be_bytes());
    }
    p.byte(1);
    b.send(p.finish()).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    b.send(item_place([8, 64, 6], 50)).await;
    b.wait(|o| o.menu_type == 12 && o.menu_stacks.len() == 46)
        .await;
    let win = b.observe().menu.unwrap();
    b.send(place_recipe(win, 6, false)).await;
    b.wait(|o| o.menu_stacks[0] == Item::Furnace).await;
    b.send(menu_click(win, b.observe().menu_revision, 0, 0, 1))
        .await;
    b.wait(|o| o.menu_stacks.contains(&Item::Furnace)).await;
    let mut close = login::Encoder::new(0x13);
    close.varint(win);
    b.send(close.finish()).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let slot = b.observe().stacks[36..45]
        .iter()
        .position(|&s| s == Item::Furnace)
        .unwrap();
    let second = [6, 64, 8];
    b.sequence(vec![vec![0x36, 0, slot as u8], item_place([6, 63, 8], 51)])
        .await;
    b.wait(|o| o.blocks.get(&second) == Some(&Material::Furnace.state()))
        .await;
    store.checkpoint(&server.service).await.unwrap();
    assert!(
        std::fs::read(directory.join("world.smol"))
            .unwrap()
            .starts_with(b"SMOLWS05")
    );
    assert!(!b.stop().await.server_closed);
    server.stop().await;
    drop(store);

    // Roll back to pre-upgrade V4 backup and confirm clean restore.
    std::fs::copy(&v4_backup, directory.join("world.smol")).unwrap();
    let (service, _store) = fresh(false);
    let world = service.default_world().unwrap();
    let furnaces = service.worlds.furnaces(world).unwrap();
    assert!(furnaces.contains(origin) && !furnaces.contains(second));
    service.shutdown().await.unwrap();
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
#[ignore = "measurement probe for multi-furnace RSS, wire light bytes and latency"]
async fn measure_furnace_block_light_profile() {
    use crate::gameplay::{InventoryPolicy, ItemConfig};
    use wire::pvp::Item;

    fn rss_kib() -> usize {
        let out = std::process::Command::new("ps")
            .args(["-o", "rss=", "-p", &std::process::id().to_string()])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
    }

    let base = terrain_fixture();
    let mut service =
        Service::with_terrain_instances(1, WorldProfile::builder(), base, [8.5, 64., 8.5]).unwrap();
    service
        .configure_items(ItemConfig {
            policy: InventoryPolicy::ItemsKeep,
            ..Default::default()
        })
        .unwrap();
    service.configure_crafting(true).unwrap();
    let world = service.default_world().unwrap();
    let mut initial = vec![([8, 64, 6], Material::CraftingTable)];
    let mut quarry = Vec::new();
    for y in [65, 64] {
        for x in 7..=10 {
            for z in 10..=11 {
                quarry.push([x, y, z]);
                initial.push(([x, y, z], Material::Stone));
            }
        }
    }
    service.edit_terrain(world, initial).await.unwrap();
    let service = Arc::new(service);
    service.start_active_furnace_lighting();

    let idle_rss_kib = rss_kib();
    let overlay_idle = service.worlds.terrain_snapshot(world).unwrap();
    let idle_overlay_bytes = overlay_idle.logical_bytes();
    drop(overlay_idle);

    let server = Server::serve_service(service, 1, false).await;
    let mut clients = Vec::new();
    for _ in 0..4 {
        clients.push(Client::stationary(server.address).await);
    }
    let a = &clients[0];
    let b = &clients[1];
    a.wait(|o| o.blocks.get(&[8, 64, 6]) == Some(&Material::CraftingTable.state()))
        .await;
    a.send(vec![0x36, 0, 1]).await;
    for (idx, pos) in quarry.into_iter().enumerate() {
        let seq = 100 + (idx as i32) * 2;
        a.send(item_dig(0, pos, seq)).await;
        a.wait(|o| o.block_acks.contains(&seq)).await;
        tokio::time::sleep(Duration::from_millis(260)).await;
        a.send(item_dig(3, pos, seq + 1)).await;
        a.wait(|o| o.blocks.get(&pos) == Some(&0)).await;
    }
    tokio::time::sleep(Duration::from_millis(550)).await;
    for spot in [
        [7.5f64, 64., 10.5],
        [9.5, 64., 10.5],
        [7.5, 64., 11.5],
        [9.5, 64., 11.5],
    ] {
        let mut p = login::Encoder::new(0x1e);
        for v in spot {
            p.raw(&v.to_be_bytes());
        }
        p.byte(1);
        a.send(p.finish()).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    a.wait(|o| o.stacks.iter().any(|s| s.id() == 62 && s.count() >= 16))
        .await;
    let mut p = login::Encoder::new(0x1e);
    for v in [8.5f64, 64., 8.5] {
        p.raw(&v.to_be_bytes());
    }
    p.byte(1);
    a.send(p.finish()).await;
    tokio::time::sleep(Duration::from_millis(100)).await;

    a.send(item_place([8, 64, 6], 200)).await;
    a.wait(|o| o.menu_type == 12 && o.menu_stacks.len() == 46)
        .await;
    let table_win = a.observe().menu.unwrap();
    a.send(place_recipe(table_win, 6, true)).await;
    a.wait(|o| o.menu_stacks[0] == Item::Furnace).await;
    a.send(menu_click(table_win, a.observe().menu_revision, 0, 0, 1))
        .await;
    let furnace_item = |count| Item::new(Item::Furnace.id(), count, 0).unwrap();
    a.wait(|o| o.menu_stacks[0] == Item::Empty && o.menu_stacks.contains(&furnace_item(2)))
        .await;
    let mut close_t = login::Encoder::new(0x13);
    close_t.varint(table_win);
    a.send(close_t.finish()).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let f_hotbar = a.observe().stacks[36..45]
        .iter()
        .position(|&s| s.id() == Item::Furnace.id())
        .unwrap();
    let f1 = [11, 64, 8];
    let f2 = [6, 64, 8];
    a.sequence(vec![
        vec![0x36, 0, f_hotbar as u8],
        item_place([11, 63, 8], 201),
        item_place([6, 63, 8], 202),
    ])
    .await;
    a.wait(|o| {
        o.blocks.get(&f1) == Some(&Material::Furnace.state())
            && o.blocks.get(&f2) == Some(&Material::Furnace.state())
    })
    .await;
    b.wait(|o| {
        o.blocks.get(&f1) == Some(&Material::Furnace.state())
            && o.blocks.get(&f2) == Some(&Material::Furnace.state())
    })
    .await;
    a.send(item_place(f1, 203)).await;
    b.send(item_place(f2, 1)).await;
    a.wait(|o| o.menu_type == 14).await;
    b.wait(|o| o.menu_type == 14).await;

    // Pre-ignite logs into slots 0; pick up fuel for trigger measurements.
    let win_a = a.observe().menu.unwrap();
    a.send(menu_click(win_a, a.observe().menu_revision, 37, 0, 1))
        .await;
    a.wait(|o| o.menu_stacks[0] == Item::named("minecraft:oak_log", 4).unwrap())
        .await;
    let stick_pos_in_inv = {
        // Use plank in slot 33 (hotbar 3, oak_planks = 300 ticks = 15s) or craft stick first:
        // Use shift-click? Wait: let's place oak_planks on f2 and craft/use oak_planks on f1?
        // Using 1 plank consumes 300 ticks (15s), or 1 wooden sword / log / planks. Let's put 1 oak_planks from slot 33!
        33i16
    };
    let win_b = b.observe().menu.unwrap();
    b.send(menu_click(win_b, b.observe().menu_revision, 37, 0, 1))
        .await;
    b.wait(|o| o.menu_stacks[0] == Item::named("minecraft:oak_log", 4).unwrap())
        .await;

    // Measure f1 ignition light bytes + latency.
    let before_f1 = a.observe().light_bytes_received;
    let t_f1 = Instant::now();
    a.send(menu_click(
        win_a,
        a.observe().menu_revision,
        stick_pos_in_inv,
        0,
        1,
    ))
    .await;
    a.wait(|o| o.block_light_at([12, 64, 8]) == 12).await;
    let f1_ignite_latency_us = t_f1.elapsed().as_micros() as u64;
    let f1_ignite_bytes_per_client = a.observe().light_bytes_received - before_f1;

    // Measure f2 ignition light bytes + latency.
    let before_f2 = b.observe().light_bytes_received;
    let t_f2 = Instant::now();
    b.send(menu_click(win_b, b.observe().menu_revision, 33, 0, 1))
        .await;
    b.wait(|o| o.block_light_at([7, 64, 8]) == 12).await;
    let f2_ignite_latency_us = t_f2.elapsed().as_micros() as u64;
    let f2_ignite_bytes_per_client = b.observe().light_bytes_received - before_f2;

    let mut close_a = login::Encoder::new(0x13);
    close_a.varint(win_a);
    let mut close_b = login::Encoder::new(0x13);
    close_b.varint(win_b);
    a.send(close_a.finish()).await;
    b.send(close_b.finish()).await;
    tokio::time::sleep(Duration::from_millis(100)).await;

    let active_rss_kib = rss_kib();
    let overlay_lit = server.service.worlds.terrain_snapshot(world).unwrap();
    let lit_overlay_bytes = overlay_lit.logical_bytes();
    let lit_block_sections = overlay_lit.block_light_sections().count();
    drop(overlay_lit);

    // Measure neighbor stone wall placement & break light bytes + latency.
    let before_wall = a.observe().light_bytes_received;
    let t_wall = Instant::now();
    a.sequence(vec![vec![0x36, 0, 2], item_place([7, 63, 8], 210)])
        .await;
    a.wait(|o| {
        o.blocks.get(&[7, 64, 8]) == Some(&Material::Stone.state())
            && o.block_light_at([8, 64, 8]) == 10
    })
    .await;
    let wall_place_latency_us = t_wall.elapsed().as_micros() as u64;
    let wall_place_bytes_per_client = a.observe().light_bytes_received - before_wall;

    let before_break_wall = a.observe().light_bytes_received;
    let t_break_wall = Instant::now();
    a.send(vec![0x36, 0, 1]).await;
    a.send(item_dig(0, [7, 64, 8], 211)).await;
    a.wait(|o| o.block_acks.contains(&211)).await;
    tokio::time::sleep(Duration::from_millis(260)).await;
    a.send(item_dig(3, [7, 64, 8], 212)).await;
    a.wait(|o| o.blocks.get(&[7, 64, 8]) == Some(&0) && o.block_light_at([8, 64, 8]) == 11)
        .await;
    let wall_break_latency_us = t_break_wall.elapsed().as_micros() as u64;
    let wall_break_bytes_per_client = a.observe().light_bytes_received - before_break_wall;

    // Break both furnaces to measure empty_block clear packet bytes + latency.
    let before_clear = a.observe().light_bytes_received;
    let t_clear = Instant::now();
    for (idx, pos) in [f1, f2].into_iter().enumerate() {
        let seq = 220 + (idx as i32) * 2;
        a.send(item_dig(0, pos, seq)).await;
        a.wait(|o| o.block_acks.contains(&seq)).await;
        tokio::time::sleep(Duration::from_millis(750)).await;
        a.send(item_dig(3, pos, seq + 1)).await;
        a.wait(|o| o.blocks.get(&pos) == Some(&0)).await;
    }
    a.wait(|o| o.block_light_at([7, 64, 8]) == 0 && o.block_light_at([12, 64, 8]) == 0)
        .await;
    let clear_latency_us = t_clear.elapsed().as_micros() as u64;
    let clear_bytes_per_client = a.observe().light_bytes_received - before_clear;

    let overlay_cleared = server.service.worlds.terrain_snapshot(world).unwrap();
    let cleared_block_sections = overlay_cleared.block_light_sections().count();
    let cleared_overlay_bytes = overlay_cleared.logical_bytes();
    drop(overlay_cleared);

    let perf_snapshot = crate::perf::snapshot();
    for client in clients {
        assert!(!client.stop().await.server_closed);
    }
    let _ = server.stop().await;
    let after_rss_kib = rss_kib();
    println!(
        "FURNACE_LIGHT_MEASUREMENTS={}",
        serde_json::json!({
            "idle_rss_kib": idle_rss_kib,
            "active_rss_kib": active_rss_kib,
            "post_disconnect_rss_kib": after_rss_kib,
            "idle_overlay_bytes": idle_overlay_bytes,
            "lit_overlay_bytes": lit_overlay_bytes,
            "lit_block_sections": lit_block_sections,
            "cleared_overlay_bytes": cleared_overlay_bytes,
            "cleared_block_sections": cleared_block_sections,
            "f1_ignite_bytes_per_client": f1_ignite_bytes_per_client,
            "f2_ignite_bytes_per_client": f2_ignite_bytes_per_client,
            "wall_place_bytes_per_client": wall_place_bytes_per_client,
            "wall_break_bytes_per_client": wall_break_bytes_per_client,
            "clear_both_bytes_per_client": clear_bytes_per_client,
            "f1_ignite_latency_us": f1_ignite_latency_us,
            "f2_ignite_latency_us": f2_ignite_latency_us,
            "wall_place_latency_us": wall_place_latency_us,
            "wall_break_latency_us": wall_break_latency_us,
            "clear_both_latency_us": clear_latency_us,
            "furnace_light_us_histogram": perf_snapshot["furnace_light_us"],
        })
    );
}

#[tokio::test]
async fn disconnecting_viewer_during_active_combat_does_not_increment_slow_viewers() {
    let server = Server::configured(2, false, true).await;
    for _round in 0..8 {
        let mut clients = Vec::new();
        for _ in 0..16 {
            clients.push(Client::start(server.address, true, false).await);
        }
        tokio::time::sleep(Duration::from_millis(450)).await;
        let targets: Vec<i32> = clients
            .iter()
            .filter_map(|c| c.observe().entities.keys().next().copied())
            .collect();
        let mut stops = tokio::task::JoinSet::new();
        for client in clients.drain(..14) {
            stops.spawn(async move {
                let s = client.stop().await;
                assert!(!s.server_closed);
            });
        }
        for client in &clients {
            let mut e = login::Encoder::new(9);
            e.string("burst chat");
            e.raw(&[0; 16]);
            e.boolean(false);
            e.varint(0);
            e.raw(&[0; 3]);
            e.byte(1);
            let mut packets = vec![e.finish()];
            if let Some(&target) = targets.first() {
                let mut attack = login::Encoder::new(1);
                attack.varint(target);
                packets.push(attack.finish());
            }
            client.sequence(packets).await;
        }
        while let Some(res) = stops.join_next().await {
            res.unwrap();
        }
        for client in clients {
            assert!(!client.stop().await.server_closed);
        }
        tokio::time::timeout(Duration::from_secs(3), async {
            while server.network.snapshot().active != 0 || !server.service.worlds.empty() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
    }
    let (s, n) = server.stop().await;
    assert_eq!(s.slow_viewers, 0);
    assert_eq!(n.protocol_errors, 0);
    assert_eq!(n.timeouts, 0);
}

fn item_place_face(pos: [i32; 3], face: i32, sequence: i32) -> Vec<u8> {
    let mut p = login::Encoder::new(0x42);
    p.varint(0);
    p.raw(&play::pack_block_pos(pos).to_be_bytes());
    p.varint(face);
    for v in [0.5f32, 0.5, 0.5] {
        p.raw(&v.to_be_bytes());
    }
    p.boolean(false);
    p.boolean(false);
    p.varint(sequence);
    p.finish()
}

async fn equip_item(client: &Client, item_id: i32) -> u8 {
    if let Some(hotbar) = client.observe().stacks[36..45]
        .iter()
        .position(|s| s.id() == item_id)
    {
        return hotbar as u8;
    }
    let slot = client.observe().stacks[9..36]
        .iter()
        .position(|s| s.id() == item_id)
        .unwrap_or_else(|| panic!("missing item {item_id} in {:?}", client.observe().stacks))
        + 9;
    client
        .send(item_click(client.observe().revision, slot as i16, 0, 0))
        .await;
    client.wait(|o| o.cursor.id() == item_id).await;
    client
        .send(item_click(client.observe().revision, 44, 0, 0))
        .await;
    client.wait(|o| o.stacks[44].id() == item_id).await;
    if client.observe().cursor != wire::pvp::Item::Empty {
        client
            .send(item_click(client.observe().revision, slot as i16, 0, 0))
            .await;
        client.wait(|o| o.cursor == wire::pvp::Item::Empty).await;
    }
    8
}

#[tokio::test]
async fn craftable_chests_torches_and_tools_survive_v6_checkpoint() {
    use crate::{
        gameplay::{InventoryPolicy, ItemConfig},
        world_save::WorldSave,
    };
    use openssl::sha::sha256;
    use wire::pvp::Item;

    let root = std::env::temp_dir().join(format!("smc-chests-torches-v6-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let source = root.join("source");
    std::fs::create_dir_all(&source).unwrap();
    let region_dir = source.join("region");
    std::fs::create_dir_all(&region_dir).unwrap();
    let region_marker = region_dir.join("r.0.0.mca");
    std::fs::write(&region_marker, b"read-only-anvil-marker").unwrap();
    let marker_hash = sha256(&std::fs::read(&region_marker).unwrap());
    let directory = root.join("checkpoint");
    let base = terrain_fixture();
    let fresh = |per_world: usize| {
        let mut service = Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            Arc::clone(&base),
            [8.5, 64., 8.5],
        )
        .unwrap();
        service
            .configure_items(ItemConfig {
                policy: InventoryPolicy::ItemsKeep,
                per_world,
                ..Default::default()
            })
            .unwrap();
        service.configure_crafting(true).unwrap();
        let (store, _) =
            WorldSave::open_with_containers(&mut service, &source, &directory, None, None).unwrap();
        (Arc::new(service), Arc::new(store))
    };

    let log = |count| Item::named("minecraft:oak_log", count).unwrap();
    let planks = |count| Item::named("minecraft:oak_planks", count).unwrap();
    let stick = |count| Item::named("minecraft:stick", count).unwrap();
    let coal = |count| Item::named("minecraft:coal", count).unwrap();
    let charcoal = |count| Item::named("minecraft:charcoal", count).unwrap();
    let torch_item = |count| Item::new(Item::Torch.id(), count, 0).unwrap();
    let chest_item = |count| Item::new(Item::Chest.id(), count, 0).unwrap();
    let coal_ore = Material::parse("minecraft:coal_ore", None).unwrap();

    // Seed initial pre-V6 checkpoint (no containers yet) to verify rollback later.
    let (service, store) = fresh(1024);
    let table = [8, 64, 6];
    let furnace = [10, 64, 6];
    let support_wall = [5, 65, 8];
    let floor_wall = [5, 64, 8];
    let coal_spots = [[7, 64, 10], [8, 64, 10]];
    let stone_quarry = [
        [9, 64, 10],
        [10, 64, 10],
        [9, 64, 11],
        [10, 64, 11],
        [9, 65, 10],
        [10, 65, 10],
        [9, 65, 11],
        [10, 65, 11],
    ];
    let dirt_pos = [6, 64, 11];
    let mut additions = vec![
        (table, Material::CraftingTable),
        (floor_wall, Material::Stone),
        (support_wall, Material::Stone),
        ([8, 66, 8], Material::Stone),
        (dirt_pos, Material::parse("minecraft:dirt", None).unwrap()),
    ];
    for pos in coal_spots {
        additions.push((pos, coal_ore));
    }
    for pos in stone_quarry {
        additions.push((pos, Material::Stone));
    }
    service
        .edit_terrain(service.default_world().unwrap(), additions)
        .await
        .unwrap();
    store.checkpoint(&service).await.unwrap();
    let v5_backup = directory.join("world.smol.v5");
    std::fs::copy(directory.join("world.smol"), &v5_backup).unwrap();

    let server = Server::serve_service(service, 1, false).await;
    let a = Client::stationary(server.address).await;
    let b = Client::stationary(server.address).await;
    let c = Client::stationary(server.address).await;
    a.wait(|o| {
        o.recipe_count == Some(73)
            && o.stacks[43] == log(4)
            && o.blocks.get(&table) == Some(&Material::CraftingTable.state())
            && o.blocks.get(&support_wall) == Some(&Material::Stone.state())
    })
    .await;

    // Give A extra oak_log, cobblestone, dirt via personal crafting + furnace charcoal + mining coal_ore.
    // Convert 2 oak_logs -> 8 planks, 2 planks -> 4 sticks; smelt 1 oak_log in furnace using planks -> charcoal.
    a.send(place_recipe(0, 0, false)).await;
    a.wait(|o| o.stacks[0] == planks(4)).await;
    a.send(item_click(a.observe().revision, 0, 0, 1)).await;
    a.wait(|o| o.stacks[0] == Item::Empty && o.stacks[39] == planks(5))
        .await;
    a.send(place_recipe(0, 0, false)).await;
    a.wait(|o| o.stacks[0] == planks(4)).await;
    a.send(item_click(a.observe().revision, 0, 0, 1)).await;
    a.wait(|o| o.stacks[0] == Item::Empty && o.stacks[39] == planks(9))
        .await;
    a.send(place_recipe(0, 0, false)).await;
    a.wait(|o| o.stacks[0] == planks(4)).await;
    a.send(item_click(a.observe().revision, 0, 0, 1)).await;
    a.wait(|o| o.stacks[0] == Item::Empty && o.stacks[39] == planks(13))
        .await;
    a.send(place_recipe(0, 1, false)).await;
    a.wait(|o| o.stacks[0] == stick(4)).await;
    a.send(item_click(a.observe().revision, 0, 0, 1)).await;
    a.wait(|o| o.stacks[0] == Item::Empty && o.stacks.contains(&stick(4)))
        .await;
    a.send(place_recipe(0, 1, false)).await;
    a.wait(|o| o.stacks[0] == stick(4)).await;
    a.send(item_click(a.observe().revision, 0, 0, 1)).await;
    a.wait(|o| o.stacks[0] == Item::Empty && o.stacks.contains(&stick(8)))
        .await;

    // Mine 2 coal_ore + 8 stone with starter IronPickaxe (slot 37) to obtain coal & cobblestone.
    let mut seq = 0i32;
    let mut next_seq = || {
        seq += 1;
        seq
    };
    a.send(vec![0x36, 0, 1]).await;
    for pos in coal_spots {
        let s0 = next_seq();
        let s1 = next_seq();
        a.send(item_dig(0, pos, s0)).await;
        a.wait(|o| o.block_acks.contains(&s0)).await;
        tokio::time::sleep(Duration::from_millis(800)).await;
        a.send(item_dig(3, pos, s1)).await;
        a.wait(|o| o.blocks.get(&pos) == Some(&0)).await;
    }
    for pos in stone_quarry {
        let s0 = next_seq();
        let s1 = next_seq();
        a.send(item_dig(0, pos, s0)).await;
        a.wait(|o| o.block_acks.contains(&s0)).await;
        tokio::time::sleep(Duration::from_millis(260)).await;
        a.send(item_dig(3, pos, s1)).await;
        a.wait(|o| o.blocks.get(&pos) == Some(&0)).await;
    }
    tokio::time::sleep(Duration::from_millis(550)).await;
    for spot in [
        [7.5f64, 64., 10.5],
        [8.5, 64., 10.5],
        [9.5, 64., 10.5],
        [10.5, 64., 10.5],
        [9.5, 64., 11.5],
        [10.5, 64., 11.5],
    ] {
        let mut p = login::Encoder::new(0x1e);
        for v in spot {
            p.raw(&v.to_be_bytes());
        }
        p.byte(1);
        a.send(p.finish()).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    a.wait(|o| {
        o.stacks
            .iter()
            .any(|s| s.id() == coal(1).id() && s.count() >= 2)
            && o.stacks.iter().any(|s| s.id() == 62 && s.count() >= 8)
    })
    .await;
    let mut move_table = login::Encoder::new(0x1e);
    for v in [8.5f64, 64., 8.5] {
        move_table.raw(&v.to_be_bytes());
    }
    move_table.byte(1);
    a.send(move_table.finish()).await;
    tokio::time::sleep(Duration::from_millis(80)).await;

    // Craft torches in 2x2 personal grid using recipe 7 (1 coal + 1 stick -> 4 torches).
    a.send(place_recipe(0, 7, false)).await;
    a.wait(|o| o.stacks[0] == torch_item(4)).await;
    a.send(item_click(a.observe().revision, 0, 0, 1)).await;
    a.wait(|o| o.stacks[0] == Item::Empty && o.stacks.contains(&torch_item(4)))
        .await;

    // Craft and place furnace via Crafting Table so we can smelt oak_log -> charcoal.
    let prev_menu = a.observe().menu;
    let s = next_seq();
    a.send(item_place(table, s)).await;
    a.wait(|o| o.menu != prev_menu && o.menu_type == 12 && o.menu_stacks.len() == 46)
        .await;
    let win = a.observe().menu.unwrap();
    a.send(place_recipe(win, 6, false)).await;
    a.wait(|o| o.menu_stacks[0] == Item::Furnace).await;
    a.send(menu_click(win, a.observe().menu_revision, 0, 0, 1))
        .await;
    a.wait(|o| o.menu_stacks[0] == Item::Empty && o.menu_stacks.contains(&Item::Furnace))
        .await;
    let mut close_t = login::Encoder::new(0x13);
    close_t.varint(win);
    a.send(close_t.finish()).await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    let furnace_hotbar = equip_item(&a, Item::Furnace.id()).await;
    let s = next_seq();
    a.sequence(vec![
        vec![0x36, 0, furnace_hotbar],
        item_place([10, 63, 6], s),
    ])
    .await;
    a.wait(|o| o.blocks.get(&furnace) == Some(&Material::Furnace.state()))
        .await;

    // Smelt remaining oak_log with 1 plank to verify charcoal also crafts torches in 2x2 grid.
    let s = next_seq();
    a.send(item_place(furnace, s)).await;
    a.wait(|o| o.menu_type == 14 && o.menu_stacks.len() == 39)
        .await;
    let fwin = a.observe().menu.unwrap();
    let f_log_slot = a.observe().menu_stacks[3..]
        .iter()
        .position(|s| s.id() == log(1).id())
        .unwrap()
        + 3;
    let f_plank_slot = a.observe().menu_stacks[3..]
        .iter()
        .position(|s| s.id() == planks(1).id())
        .unwrap()
        + 3;
    a.send(menu_click(
        fwin,
        a.observe().menu_revision,
        f_log_slot as i16,
        0,
        1,
    ))
    .await;
    a.wait(|o| o.menu_stacks[0] == log(1)).await;
    a.send(menu_click(
        fwin,
        a.observe().menu_revision,
        f_plank_slot as i16,
        0,
        0,
    ))
    .await;
    a.wait(|o| o.menu_cursor.id() == planks(1).id()).await;
    a.send(menu_click(fwin, a.observe().menu_revision, 1, 1, 0))
        .await;
    a.wait(|o| o.menu_stacks[1] == planks(1)).await;
    a.send(menu_click(
        fwin,
        a.observe().menu_revision,
        f_plank_slot as i16,
        0,
        0,
    ))
    .await;
    a.wait(|o| o.menu_cursor == Item::Empty).await;
    tokio::time::timeout(Duration::from_secs(12), async {
        while a.observe().menu_stacks.get(2) != Some(&charcoal(1)) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    a.send(menu_click(fwin, a.observe().menu_revision, 2, 0, 1))
        .await;
    a.wait(|o| o.menu_stacks[2] == Item::Empty && o.menu_stacks.contains(&charcoal(1)))
        .await;
    let mut close_f = login::Encoder::new(0x13);
    close_f.varint(fwin);
    a.send(close_f.finish()).await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    // Remove the temporary furnace so only torch light remains active later.
    let pick_hotbar = equip_item(&a, Item::IronPickaxe.id()).await;
    a.send(vec![0x36, 0, pick_hotbar]).await;
    let s0 = next_seq();
    let s1 = next_seq();
    a.send(item_dig(0, furnace, s0)).await;
    a.wait(|o| o.block_acks.contains(&s0)).await;
    tokio::time::sleep(Duration::from_millis(750)).await;
    a.send(item_dig(3, furnace, s1)).await;
    a.wait(|o| o.blocks.get(&furnace) == Some(&0)).await;

    // Personal 2x2 charcoal + stick -> 4 more torches (now stack of 8 torches!).
    let char_slot = a.observe().stacks[9..]
        .iter()
        .position(|&s| s == charcoal(1))
        .unwrap()
        + 9;
    let stick_slot = a.observe().stacks[9..]
        .iter()
        .position(|s| s.id() == stick(1).id())
        .unwrap()
        + 9;
    a.send(item_click(a.observe().revision, char_slot as i16, 0, 0))
        .await;
    a.wait(|o| o.cursor == charcoal(1)).await;
    a.send(item_click(a.observe().revision, 1, 0, 0)).await;
    a.wait(|o| o.cursor == Item::Empty && o.stacks[1] == charcoal(1))
        .await;
    a.send(item_click(a.observe().revision, stick_slot as i16, 0, 0))
        .await;
    a.wait(|o| o.cursor.id() == stick(1).id()).await;
    a.send(item_click(a.observe().revision, 3, 1, 0)).await;
    a.wait(|o| o.stacks[3] == stick(1) && o.stacks[0] == torch_item(4))
        .await;
    a.send(item_click(a.observe().revision, stick_slot as i16, 0, 0))
        .await;
    a.wait(|o| o.cursor == Item::Empty).await;
    a.send(item_click(a.observe().revision, 0, 0, 1)).await;
    a.wait(|o| o.stacks[0] == Item::Empty && o.stacks.contains(&torch_item(8)))
        .await;

    // Open Crafting Table at [8, 64, 6]: test mirrored WoodenAxe + WoodenShovel + 2 chests!
    let mut move_center = login::Encoder::new(0x1e);
    for v in [8.5f64, 64., 8.5] {
        move_center.raw(&v.to_be_bytes());
    }
    move_center.byte(1);
    a.send(move_center.finish()).await;
    tokio::time::sleep(Duration::from_millis(80)).await;

    let prev_menu = a.observe().menu;
    let s = next_seq();
    a.send(item_place(table, s)).await;
    a.wait(|o| o.menu != prev_menu && o.menu_type == 12 && o.menu_stacks.len() == 46)
        .await;
    let win = a.observe().menu.unwrap();
    let plank_slot_m = a.observe().menu_stacks[10..]
        .iter()
        .position(|s| s.id() == planks(1).id())
        .unwrap()
        + 10;
    let stick_slot_m = a.observe().menu_stacks[10..]
        .iter()
        .position(|s| s.id() == stick(1).id())
        .unwrap()
        + 10;
    // Mirrored wooden_axe in 3x3 table slots 2, 3, 6 (planks) and 5, 8 (sticks).
    for (cell, expected) in [
        (plank_slot_m as i16, 0),
        (2, planks(1).id()),
        (3, planks(1).id()),
        (6, planks(1).id()),
        (plank_slot_m as i16, 0),
    ] {
        tokio::time::sleep(Duration::from_millis(35)).await;
        a.send(menu_click(
            win,
            a.observe().menu_revision,
            cell,
            u8::from(expected != 0),
            0,
        ))
        .await;
        if expected != 0 {
            a.wait(|o| o.menu_stacks[cell as usize].id() == expected)
                .await;
        } else {
            tokio::time::sleep(Duration::from_millis(35)).await;
        }
    }
    a.wait(|o| o.menu_cursor == Item::Empty).await;
    for (cell, expected) in [
        (stick_slot_m as i16, 0),
        (5, stick(1).id()),
        (8, stick(1).id()),
        (stick_slot_m as i16, 0),
    ] {
        tokio::time::sleep(Duration::from_millis(35)).await;
        a.send(menu_click(
            win,
            a.observe().menu_revision,
            cell,
            u8::from(expected != 0),
            0,
        ))
        .await;
        if expected != 0 {
            a.wait(|o| o.menu_stacks[cell as usize].id() == expected)
                .await;
        } else {
            tokio::time::sleep(Duration::from_millis(35)).await;
        }
    }
    a.wait(|o| o.menu_cursor == Item::Empty && o.menu_stacks[0] == Item::WoodenAxe)
        .await;
    tokio::time::sleep(Duration::from_millis(35)).await;
    a.send(menu_click(win, a.observe().menu_revision, 0, 0, 1))
        .await;
    a.wait(|o| o.menu_stacks[0] == Item::Empty && o.menu_stacks.contains(&Item::WoodenAxe))
        .await;

    // Craft WoodenShovel (recipe 12) via place_recipe.
    tokio::time::sleep(Duration::from_millis(50)).await;
    a.send(place_recipe(win, 12, false)).await;
    a.wait(|o| o.menu_stacks[0] == Item::WoodenShovel).await;
    tokio::time::sleep(Duration::from_millis(35)).await;
    a.send(menu_click(win, a.observe().menu_revision, 0, 0, 1))
        .await;
    a.wait(|o| o.menu_stacks.contains(&Item::WoodenShovel))
        .await;

    let mut close_t = login::Encoder::new(0x13);
    close_t.varint(win);
    a.send(close_t.finish()).await;
    tokio::time::sleep(Duration::from_millis(80)).await;

    // Verify WoodenShovel digs dirt in ~400ms (8 ticks) quickly!
    let shovel_hotbar = equip_item(&a, Item::WoodenShovel.id()).await;
    a.send(vec![0x36, 0, shovel_hotbar]).await;
    let s0 = next_seq();
    let s1 = next_seq();
    a.send(item_dig(0, dirt_pos, s0)).await;
    a.wait(|o| o.block_acks.contains(&s0)).await;
    tokio::time::sleep(Duration::from_millis(450)).await;
    a.send(item_dig(3, dirt_pos, s1)).await;
    a.wait(|o| o.blocks.get(&dirt_pos) == Some(&0)).await;

    // Spawn 3 oak_logs, chop with WoodenAxe -> planks -> craft a stack of 2 chests!
    let log_spots = [[6, 64, 10], [7, 64, 10], [8, 64, 10]];
    let oak_log_mat = Material::parse("minecraft:oak_log", None).unwrap();
    server
        .service
        .edit_terrain(
            server.worlds[0],
            log_spots.into_iter().map(|p| (p, oak_log_mat)).collect(),
        )
        .await
        .unwrap();
    a.wait(|o| {
        log_spots
            .iter()
            .all(|p| o.blocks.get(p) == Some(&oak_log_mat.state()))
    })
    .await;
    let axe_hotbar = equip_item(&a, Item::WoodenAxe.id()).await;
    a.send(vec![0x36, 0, axe_hotbar]).await;
    for pos in log_spots {
        let s0 = next_seq();
        let s1 = next_seq();
        a.send(item_dig(0, pos, s0)).await;
        a.wait(|o| o.block_acks.contains(&s0)).await;
        tokio::time::sleep(Duration::from_millis(1600)).await;
        a.send(item_dig(3, pos, s1)).await;
        a.wait(|o| o.blocks.get(&pos) == Some(&0)).await;
    }
    tokio::time::sleep(Duration::from_millis(550)).await;
    for spot in [[6.5f64, 64., 10.5], [7.5, 64., 10.5], [8.5, 64., 10.5]] {
        let mut collect_log = login::Encoder::new(0x1e);
        for v in spot {
            collect_log.raw(&v.to_be_bytes());
        }
        collect_log.byte(1);
        a.send(collect_log.finish()).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    a.wait(|o| {
        o.stacks
            .iter()
            .any(|s| s.id() == log(1).id() && s.count() >= 3)
    })
    .await;
    let mut back_center = login::Encoder::new(0x1e);
    for v in [8.5f64, 64., 8.5] {
        back_center.raw(&v.to_be_bytes());
    }
    back_center.byte(1);
    a.send(back_center.finish()).await;
    tokio::time::sleep(Duration::from_millis(80)).await;

    for _ in 0..3 {
        tokio::time::sleep(Duration::from_millis(35)).await;
        a.send(place_recipe(0, 0, false)).await;
        a.wait(|o| o.stacks[0] == planks(4)).await;
        tokio::time::sleep(Duration::from_millis(35)).await;
        a.send(item_click(a.observe().revision, 0, 0, 1)).await;
        a.wait(|o| o.stacks[0] == Item::Empty).await;
    }

    // Open Crafting Table and shift-craft 2 chests into a stacked slot (uses max=true on recipe 8)!
    let prev_menu = a.observe().menu;
    let s = next_seq();
    a.send(item_place(table, s)).await;
    a.wait(|o| o.menu != prev_menu && o.menu_type == 12 && o.menu_stacks.len() == 46)
        .await;
    let win = a.observe().menu.unwrap();
    a.send(place_recipe(win, 8, true)).await;
    a.wait(|o| o.menu_stacks[0] == chest_item(1)).await;
    tokio::time::sleep(Duration::from_millis(35)).await;
    a.send(menu_click(win, a.observe().menu_revision, 0, 0, 1))
        .await;
    a.wait(|o| o.menu_stacks[0] == Item::Empty && o.menu_stacks.contains(&chest_item(2)))
        .await;
    let mut close_t = login::Encoder::new(0x13);
    close_t.varint(win);
    a.send(close_t.finish()).await;
    tokio::time::sleep(Duration::from_millis(80)).await;

    // Place 2 independent chests FROM the stack of 2 chests (testing count > 1 placement!).
    let chest_hotbar = equip_item(&a, Item::Chest.id()).await;
    let c1 = [11, 64, 8];
    let c2 = [6, 64, 8];
    let s1 = next_seq();
    let s2 = next_seq();
    a.sequence(vec![
        vec![0x36, 0, chest_hotbar],
        item_place([11, 63, 8], s1),
        item_place([6, 63, 8], s2),
    ])
    .await;
    a.wait(|o| {
        o.blocks.get(&c1) == Some(&Material::StorageChest.state())
            && o.blocks.get(&c2) == Some(&Material::StorageChest.state())
    })
    .await;
    b.wait(|o| {
        o.blocks.get(&c1) == Some(&Material::StorageChest.state())
            && o.blocks.get(&c2) == Some(&Material::StorageChest.state())
    })
    .await;

    // Concurrent viewers: A opens c1, B opens c2, C is rejected from c1; verify per-chest lid events on C!
    let s = next_seq();
    let prev_menu = a.observe().menu;
    a.send(item_place(c1, s)).await;
    b.send(item_place(c2, 1)).await;
    a.wait(|o| o.menu != prev_menu && o.menu_type == 2 && o.menu_stacks.len() == 63)
        .await;
    b.wait(|o| o.menu_type == 2 && o.menu_stacks.len() == 63)
        .await;
    c.wait(|o| {
        o.chest_lid_events.contains(&(c1, true)) && o.chest_lid_events.contains(&(c2, true))
    })
    .await;
    c.send(item_place(c1, 1)).await;
    c.wait(|o| {
        o.system_messages
            .iter()
            .any(|m| m.contains("chest is in use"))
    })
    .await;

    // A deposits damaged WoodenAxe (damage=3) into c1[0]; B deposits IronSword into c2[0]!
    let c_win_a = a.observe().menu.unwrap();
    let axe_in_a = a.observe().menu_stacks[27..]
        .iter()
        .position(|s| s.id() == Item::WoodenAxe.id())
        .unwrap()
        + 27;
    a.send(menu_click(
        c_win_a,
        a.observe().menu_revision,
        axe_in_a as i16,
        0,
        1,
    ))
    .await;
    a.wait(|o| o.menu_stacks[0].id() == Item::WoodenAxe.id() && o.menu_stacks[0].damage() == 3)
        .await;
    let c_win_b = b.observe().menu.unwrap();
    let sword_in_b = b.observe().menu_stacks[27..]
        .iter()
        .position(|s| s == &Item::IronSword)
        .unwrap()
        + 27;
    b.send(menu_click(
        c_win_b,
        b.observe().menu_revision,
        sword_in_b as i16,
        0,
        1,
    ))
    .await;
    b.wait(|o| o.menu_stacks[0] == Item::IronSword).await;

    for (client, win) in [(&a, c_win_a), (&b, c_win_b)] {
        let mut close = login::Encoder::new(0x13);
        close.varint(win);
        client.send(close.finish()).await;
    }
    c.wait(|o| {
        o.chest_lid_events.contains(&(c1, false)) && o.chest_lid_events.contains(&(c2, false))
    })
    .await;

    // Place a floor torch inside A's own cell [8, 64, 8] (stack of 8 torches!), verify ceiling rejection,
    // and place a wall torch on the north face of support_wall [5, 65, 8] -> [5, 65, 7].
    let torch_hotbar = equip_item(&a, Item::Torch.id()).await;
    let floor_torch = [8, 64, 8];
    let wall_torch = [5, 65, 7];
    let s1 = next_seq();
    let s2 = next_seq();
    let s3 = next_seq();
    a.sequence(vec![
        vec![0x36, 0, torch_hotbar],
        item_place([8, 63, 8], s1), // floor torch at player's own occupied cell [8, 64, 8]!
        item_place_face([8, 66, 8], 0, s2), // underside ceiling without floor below -> rejected!
        item_place_face(support_wall, 2, s3), // north face of [5,65,8] -> WallTorchNorth at [5,65,7]
    ])
    .await;
    a.wait(|o| {
        o.blocks.get(&floor_torch) == Some(&Material::Torch.state())
            && o.blocks.get(&wall_torch) == Some(&Material::WallTorchNorth.state())
            && o.blocks.get(&[8, 65, 8]) == Some(&0)
            && o.block_light_at(floor_torch) == 14
            && o.block_light_at([9, 64, 8]) == 13
            && o.block_light_at(wall_torch) == 14
            && o.block_light_at([5, 65, 6]) == 13
            && o.block_light_at([5, 65, 9]) < 12
    })
    .await;

    // Checkpoint upgrades to SMOLWS06; stop, restart, and confirm both chests + torch light restore!
    store.checkpoint(&server.service).await.unwrap();
    let v6_bytes = std::fs::read(directory.join("world.smol")).unwrap();
    assert!(v6_bytes.starts_with(b"SMOLWS06"));
    for client in [a, b, c] {
        assert!(!client.stop().await.server_closed);
    }
    server.stop().await;
    drop(store);

    // Restart with drop budget = 1 to verify populated chest break refuses safely, then restart normally?
    // Or test drop-budget refusal directly after restore!
    let (service, _store) = fresh(1);
    let server = Server::serve_service(service, 1, false).await;
    let a = Client::stationary(server.address).await;
    a.wait(|o| {
        o.blocks.get(&c1) == Some(&Material::StorageChest.state())
            && o.blocks.get(&c2) == Some(&Material::StorageChest.state())
            && o.blocks.get(&floor_torch) == Some(&Material::Torch.state())
            && o.blocks.get(&wall_torch) == Some(&Material::WallTorchNorth.state())
            && o.block_light_at(floor_torch) == 14
            && o.block_light_at(wall_torch) == 14
    })
    .await;
    // Open c1 and verify damaged WoodenAxe is still inside; close; try breaking c1 with per_world=1 -> refused!
    a.send(item_place(c1, 80)).await;
    a.wait(|o| {
        o.menu_type == 2
            && o.menu_stacks
                .first()
                .is_some_and(|s| s.id() == Item::WoodenAxe.id() && s.damage() == 3)
    })
    .await;
    let mut close_c1 = login::Encoder::new(0x13);
    close_c1.varint(a.observe().menu.unwrap());
    a.send(close_c1.finish()).await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    a.send(item_dig(0, c1, 81)).await;
    a.wait(|o| o.block_acks.contains(&81)).await;
    tokio::time::sleep(Duration::from_millis(3800)).await;
    a.send(item_dig(3, c1, 82)).await;
    a.wait(|o| {
        o.system_messages
            .iter()
            .any(|m| m.contains("Too many dropped items"))
    })
    .await;
    assert_eq!(
        a.observe().blocks.get(&c1),
        Some(&Material::StorageChest.state())
    );
    assert!(!a.stop().await.server_closed);
    server.stop().await;
    drop(_store);

    // Reopen with normal drop budget, break c1 (confirm chest + WoodenAxe drop), break floor_torch,
    // and break support_wall to atomically support-pop wall_torch & clear all block light!
    let (service, _store) = fresh(1024);
    let world = service.default_world().unwrap();
    let server = Server::serve_service(service, 1, false).await;
    let a = Client::stationary(server.address).await;
    a.wait(|o| o.blocks.get(&c1) == Some(&Material::StorageChest.state()))
        .await;
    a.send(item_dig(0, c1, 90)).await;
    a.wait(|o| o.block_acks.contains(&90)).await;
    tokio::time::sleep(Duration::from_millis(3800)).await;
    a.send(item_dig(3, c1, 91)).await;
    a.wait(|o| {
        o.blocks.get(&c1) == Some(&0)
            && o.items.values().any(|i| *i == chest_item(1))
            && o.items
                .values()
                .any(|i| i.id() == Item::WoodenAxe.id() && i.damage() == 3)
    })
    .await;

    // Instant-break floor_torch (hardness = 0 -> finishes on action=0).
    // Wall_torch at [5, 65, 7] is 5 Manhattan blocks away, so [8, 64, 8] drops from 14 to 9.
    a.send(item_dig(0, floor_torch, 92)).await;
    a.wait(|o| o.blocks.get(&floor_torch) == Some(&0) && o.block_light_at(floor_torch) == 9)
        .await;

    // Break supporting wall block behind wall_torch -> both support_wall and wall_torch become air,
    // torch drops cleanly, and all block-light overlay sections release to 0!
    a.send(vec![0x36, 0, 1]).await;
    a.send(item_dig(0, support_wall, 93)).await;
    a.wait(|o| o.block_acks.contains(&93)).await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    a.send(item_dig(3, support_wall, 94)).await;
    a.wait(|o| {
        o.blocks.get(&support_wall) == Some(&0)
            && o.blocks.get(&wall_torch) == Some(&0)
            && o.block_light_at(wall_torch) == 0
            && o.block_light_at(floor_torch) == 0
            && o.items.values().any(|i| i.id() == Item::Torch.id())
    })
    .await;
    assert_eq!(
        server
            .service
            .worlds
            .terrain_snapshot(world)
            .unwrap()
            .block_light_sections()
            .count(),
        0
    );
    assert!(!a.stop().await.server_closed);
    server.stop().await;
    drop(_store);

    // Roll back to pre-V6 backup and confirm source region file SHA-256 is untouched.
    std::fs::copy(&v5_backup, directory.join("world.smol")).unwrap();
    let (service, _store) = fresh(1024);
    let rolled = service.default_world().unwrap();
    assert!(!service.worlds.chests(rolled).unwrap().contains(c1));
    assert_eq!(sha256(&std::fs::read(&region_marker).unwrap()), marker_hash);
    service.shutdown().await.unwrap();
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
#[ignore = "measurement probe for torch/chest block light, wire bytes, and overlay release"]
async fn measure_torch_and_chest_profile() {
    use crate::gameplay::{InventoryPolicy, ItemConfig};
    use wire::pvp::Item;

    fn rss_kib() -> usize {
        let out = std::process::Command::new("ps")
            .args(["-o", "rss=", "-p", &std::process::id().to_string()])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
    }

    let base = terrain_fixture();
    let mut service =
        Service::with_terrain_instances(1, WorldProfile::builder(), base, [8.5, 64., 8.5]).unwrap();
    service
        .configure_items(ItemConfig {
            policy: InventoryPolicy::ItemsKeep,
            ..Default::default()
        })
        .unwrap();
    service.configure_crafting(true).unwrap();
    let world = service.default_world().unwrap();
    let wall = [11, 65, 8];
    let coal_pos = [7, 64, 10];
    service
        .edit_terrain(
            world,
            vec![
                ([8, 64, 6], Material::CraftingTable),
                ([11, 64, 8], Material::Stone),
                (wall, Material::Stone),
                (
                    coal_pos,
                    Material::parse("minecraft:coal_ore", None).unwrap(),
                ),
            ],
        )
        .await
        .unwrap();
    let idle_rss_kib = rss_kib();
    let idle_overlay_bytes = service
        .worlds
        .terrain_snapshot(world)
        .unwrap()
        .logical_bytes();
    let server = Server::serve_service(Arc::new(service), 1, false).await;
    let a = Client::stationary(server.address).await;
    let b = Client::stationary(server.address).await;
    a.wait(|o| o.recipe_count == Some(73)).await;

    // Quick setup: 1 oak_log -> 4 planks -> 4 sticks; mine 1 coal_ore -> 4 torches.
    a.send(place_recipe(0, 0, false)).await;
    a.wait(|o| o.stacks[0] == Item::named("minecraft:oak_planks", 4).unwrap())
        .await;
    a.send(item_click(a.observe().revision, 0, 0, 1)).await;
    a.wait(|o| o.stacks[0] == Item::Empty).await;
    a.send(place_recipe(0, 1, false)).await;
    a.wait(|o| o.stacks[0] == Item::named("minecraft:stick", 4).unwrap())
        .await;
    a.send(item_click(a.observe().revision, 0, 0, 1)).await;
    a.wait(|o| o.stacks[0] == Item::Empty).await;
    a.send(vec![0x36, 0, 1]).await;
    a.send(item_dig(0, coal_pos, 1)).await;
    a.wait(|o| o.block_acks.contains(&1)).await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    a.send(item_dig(3, coal_pos, 2)).await;
    a.wait(|o| o.blocks.get(&coal_pos) == Some(&0)).await;
    let mut collect = login::Encoder::new(0x1e);
    for v in [7.5f64, 64., 10.5] {
        collect.raw(&v.to_be_bytes());
    }
    collect.byte(1);
    a.send(collect.finish()).await;
    a.wait(|o| o.stacks.iter().any(|s| s.id() == 1010)).await;
    a.send(place_recipe(0, 7, false)).await;
    a.wait(|o| o.stacks[0] == Item::new(Item::Torch.id(), 4, 0).unwrap())
        .await;
    a.send(item_click(a.observe().revision, 0, 0, 1)).await;
    a.wait(|o| o.stacks[0] == Item::Empty && o.stacks.iter().any(|s| s.id() == Item::Torch.id()))
        .await;
    let torch_slot = equip_item(&a, Item::Torch.id()).await;
    let mut back = login::Encoder::new(0x1e);
    for v in [8.5f64, 64., 8.5] {
        back.raw(&v.to_be_bytes());
    }
    back.byte(1);
    a.send(back.finish()).await;
    tokio::time::sleep(Duration::from_millis(80)).await;

    // Measure floor torch light broadcast + latency.
    let before_floor = a.observe().light_bytes_received;
    let t_floor = Instant::now();
    a.sequence(vec![vec![0x36, 0, torch_slot], item_place([9, 63, 8], 10)])
        .await;
    a.wait(|o| o.block_light_at([9, 64, 8]) == 14).await;
    let floor_torch_latency_us = t_floor.elapsed().as_micros() as u64;
    let floor_torch_bytes_per_client = a.observe().light_bytes_received - before_floor;

    // Measure wall torch placement + support-pop light clear.
    let before_wall = a.observe().light_bytes_received;
    let t_wall = Instant::now();
    a.send(item_place_face(wall, 2, 11)).await;
    a.wait(|o| o.block_light_at([11, 65, 7]) == 14).await;
    let wall_torch_latency_us = t_wall.elapsed().as_micros() as u64;
    let wall_torch_bytes_per_client = a.observe().light_bytes_received - before_wall;

    let active_rss_kib = rss_kib();
    let lit_snap = server.service.worlds.terrain_snapshot(world).unwrap();
    let lit_overlay_bytes = lit_snap.logical_bytes();
    let lit_block_sections = lit_snap.block_light_sections().count();
    drop(lit_snap);

    let before_pop = a.observe().light_bytes_received;
    let t_pop = Instant::now();
    a.send(vec![0x36, 0, 1]).await;
    a.send(item_dig(0, wall, 12)).await;
    a.wait(|o| o.block_acks.contains(&12)).await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    a.send(item_dig(3, wall, 13)).await;
    a.wait(|o| {
        o.blocks.get(&wall) == Some(&0)
            && o.blocks.get(&[11, 65, 7]) == Some(&0)
            && o.block_light_at([11, 65, 7]) == 10
    })
    .await;
    let support_pop_latency_us = t_pop.elapsed().as_micros() as u64;
    let support_pop_bytes_per_client = a.observe().light_bytes_received - before_pop;

    let before_clear = a.observe().light_bytes_received;
    let t_clear = Instant::now();
    a.send(item_dig(0, [9, 64, 8], 14)).await;
    a.wait(|o| o.block_light_at([9, 64, 8]) == 0 && o.block_light_at([11, 65, 7]) == 0)
        .await;
    let clear_latency_us = t_clear.elapsed().as_micros() as u64;
    let clear_bytes_per_client = a.observe().light_bytes_received - before_clear;
    let cleared_block_sections = server
        .service
        .worlds
        .terrain_snapshot(world)
        .unwrap()
        .block_light_sections()
        .count();

    assert!(!a.stop().await.server_closed);
    assert!(!b.stop().await.server_closed);
    let _ = server.stop().await;
    let post_disconnect_rss_kib = rss_kib();
    println!(
        "CHEST_TORCH_MEASUREMENTS={}",
        serde_json::json!({
            "idle_rss_kib": idle_rss_kib,
            "active_rss_kib": active_rss_kib,
            "post_disconnect_rss_kib": post_disconnect_rss_kib,
            "idle_overlay_bytes": idle_overlay_bytes,
            "lit_overlay_bytes": lit_overlay_bytes,
            "lit_block_sections": lit_block_sections,
            "cleared_block_sections": cleared_block_sections,
            "floor_torch_bytes_per_client": floor_torch_bytes_per_client,
            "wall_torch_bytes_per_client": wall_torch_bytes_per_client,
            "support_pop_bytes_per_client": support_pop_bytes_per_client,
            "clear_light_bytes_per_client": clear_bytes_per_client,
            "floor_torch_latency_us": floor_torch_latency_us,
            "wall_torch_latency_us": wall_torch_latency_us,
            "support_pop_latency_us": support_pop_latency_us,
            "clear_light_latency_us": clear_latency_us,
        })
    );
}

#[tokio::test]
async fn directional_containers_oak_doors_diamond_armor_and_smelting() {
    use crate::{
        gameplay::{InventoryPolicy, ItemConfig, correct_tool},
        replication::items::loot,
        world_save::WorldSave,
    };
    use wire::pvp::Item;

    // 1. Direct tier-gating check for obsidian mining (iron fails, diamond succeeds).
    let obsidian = Material::parse("minecraft:obsidian", None).unwrap();
    let iron_pick = Item::new(Item::IronPickaxe.id(), 1, 0).unwrap();
    let dia_pick = Item::new(Item::DiamondPickaxe.id(), 1, 0).unwrap();
    assert!(!correct_tool(obsidian, iron_pick));
    assert_eq!(loot(obsidian, iron_pick), Item::Empty);
    assert!(correct_tool(obsidian, dia_pick));
    assert_eq!(loot(obsidian, dia_pick).id(), 394);

    let root = std::env::temp_dir().join(format!("smc-doors-diamond-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let source = root.join("source");
    std::fs::create_dir_all(source.join("region")).unwrap();
    std::fs::write(source.join("region/r.0.0.mca"), b"read-only-anvil").unwrap();
    let directory = root.join("checkpoint");
    let base = terrain_fixture();
    let fresh = || {
        let mut service = Service::with_terrain_instances(
            1,
            WorldProfile::builder(),
            Arc::clone(&base),
            [8.5, 64., 8.5],
        )
        .unwrap();
        service
            .configure_items(ItemConfig {
                policy: InventoryPolicy::ItemsKeep,
                per_world: 1024,
                ..Default::default()
            })
            .unwrap();
        service.configure_crafting(true).unwrap();
        let (store, _) =
            WorldSave::open_with_containers(&mut service, &source, &directory, None, None).unwrap();
        (Arc::new(service), Arc::new(store))
    };

    let move_look = |pos: [f64; 3], yaw: f32, pitch: f32| {
        let mut p = login::Encoder::new(0x1f);
        for v in pos {
            p.raw(&v.to_be_bytes());
        }
        p.raw(&yaw.to_be_bytes());
        p.raw(&pitch.to_be_bytes());
        p.byte(1);
        p.finish()
    };
    let use_item = |hand: i32, seq: i32| {
        let mut p = login::Encoder::new(0x43);
        p.varint(hand);
        p.varint(seq);
        p.raw(&0.0f32.to_be_bytes());
        p.raw(&0.0f32.to_be_bytes());
        p.finish()
    };

    let (service, store) = fresh();
    let world = service.default_world().unwrap();
    let door_pos = [12, 64, 8];
    let door_top = [12, 65, 8];
    let door_floor = [12, 63, 8];
    let coal_spots: Vec<[i32; 3]> = (6..=10)
        .map(|x| [x, 64, 5])
        .chain((6..=9).map(|x| [x, 64, 6]))
        .collect();
    let stone_spots: Vec<[i32; 3]> = (5..=9)
        .map(|x| [x, 64, 9])
        .chain((5..=8).map(|x| [x, 64, 10]))
        .collect();
    let iron_blk = [6, 64, 8];
    let dia_blks = [[6, 64, 7], [7, 64, 11]];
    let gold_ore = [8, 64, 11];
    let copper_ore = [9, 64, 11];
    let obsidian_pos = [10, 64, 11];
    let extra_logs = [[5, 64, 8], [5, 64, 7], [5, 64, 6]];

    let mut edits: Vec<([i32; 3], Material)> = vec![
        (
            iron_blk,
            Material::parse("minecraft:iron_block", None).unwrap(),
        ),
        (
            dia_blks[0],
            Material::parse("minecraft:diamond_block", None).unwrap(),
        ),
        (
            dia_blks[1],
            Material::parse("minecraft:diamond_block", None).unwrap(),
        ),
        (
            gold_ore,
            Material::parse("minecraft:gold_ore", None).unwrap(),
        ),
        (
            copper_ore,
            Material::parse("minecraft:copper_ore", None).unwrap(),
        ),
        (obsidian_pos, obsidian),
        (
            extra_logs[0],
            Material::parse("minecraft:oak_log", None).unwrap(),
        ),
        (
            extra_logs[1],
            Material::parse("minecraft:oak_log", None).unwrap(),
        ),
        (
            extra_logs[2],
            Material::parse("minecraft:oak_log", None).unwrap(),
        ),
        ([11, 64, 8], Material::Stone),
        ([11, 65, 8], Material::Stone),
        ([13, 64, 8], Material::Stone),
        ([13, 65, 8], Material::Stone),
    ];
    let coal_ore = Material::parse("minecraft:coal_ore", None).unwrap();
    for p in &coal_spots {
        edits.push((*p, coal_ore));
    }
    for p in &stone_spots {
        edits.push((*p, Material::Stone));
    }
    service.worlds.edit_terrain(world, edits).await.unwrap();

    let server = Server::serve_service(Arc::clone(&service), 1, false).await;
    let a = Client::stationary(server.address).await;
    let b = Client::stationary(server.address).await;
    a.wait(|o| o.recipe_count == Some(73) && o.stacks[43].count() == 4)
        .await;
    b.wait(|o| o.recipe_count == Some(73)).await;
    for pos in [
        [10.5, 64., 7.0],
        [12.5, 64., 5.5],
        [14.5, 64., 4.0],
        [14.5, 64., 2.5],
    ] {
        b.send(move_look(pos, 0., 0.)).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    let mut seq = 0i32;
    let mut next_seq = || {
        seq += 1;
        seq
    };

    // Select IronPickaxe (slot 37 -> hotbar 1) and mine resources.
    a.send(vec![0x36, 0, 1]).await;
    for &(pos, wait_ms) in &[
        (coal_spots[0], 800),
        (coal_spots[1], 800),
        (coal_spots[2], 800),
        (coal_spots[3], 800),
        (coal_spots[4], 800),
        (coal_spots[5], 800),
        (coal_spots[6], 800),
        (coal_spots[7], 800),
        (coal_spots[8], 800),
        (stone_spots[0], 300),
        (stone_spots[1], 300),
        (stone_spots[2], 300),
        (stone_spots[3], 300),
        (stone_spots[4], 300),
        (stone_spots[5], 300),
        (stone_spots[6], 300),
        (stone_spots[7], 300),
        (stone_spots[8], 300),
        (iron_blk, 1300),
        (dia_blks[0], 1300),
        (dia_blks[1], 1300),
        (gold_ore, 800),
        (copper_ore, 800),
        (extra_logs[0], 3050),
        (extra_logs[1], 3050),
        (extra_logs[2], 3050),
    ] {
        let s0 = next_seq();
        let s1 = next_seq();
        a.send(item_dig(0, pos, s0)).await;
        a.wait(|o| o.block_acks.contains(&s0)).await;
        tokio::time::sleep(Duration::from_millis(wait_ms)).await;
        a.send(item_dig(3, pos, s1)).await;
        a.wait(|o| o.blocks.get(&pos) == Some(&0)).await;
    }

    // Wait 500ms pickup cooldown and sweep across quarry rows to collect drops.
    tokio::time::sleep(Duration::from_millis(550)).await;
    for spot in [
        [6.5f64, 64., 5.5],
        [8.5, 64., 5.5],
        [10.5, 64., 5.5],
        [9.5, 64., 6.5],
        [6.5, 64., 6.5],
        [6.5, 64., 7.5],
        [5.5, 64., 8.5],
        [6.5, 64., 8.5],
        [5.5, 64., 9.5],
        [7.5, 64., 9.5],
        [9.5, 64., 9.5],
        [8.5, 64., 10.5],
        [7.5, 64., 10.5],
        [5.5, 64., 10.5],
        [8.5, 64., 8.5],
    ] {
        a.send(move_look(spot, 0., 0.)).await;
        tokio::time::sleep(Duration::from_millis(90)).await;
    }
    a.wait(|o| {
        o.stacks.iter().any(|s| s.id() == 1010 && s.count() >= 9)
            && o.stacks.iter().any(|s| s.id() == 62 && s.count() >= 9)
            && o.stacks.iter().any(|s| s.id() == 119 && s.count() >= 1)
            && o.stacks.iter().any(|s| s.id() == 129 && s.count() >= 2)
            && o.stacks.iter().any(|s| s.id() == 1021 && s.count() >= 1)
            && o.stacks.iter().any(|s| s.id() == 1019 && s.count() >= 1)
            && o.stacks.iter().any(|s| s.id() == 163 && s.count() >= 7)
    })
    .await;

    // Craft 28 oak planks (7 logs), 4 sticks, and a crafting table in personal inventory.
    for _ in 0..7 {
        a.send(place_recipe(0, 0, false)).await;
        a.wait(|o| o.stacks[0].id() == 63).await;
        a.send(item_click(a.observe().revision, 0, 0, 1)).await;
        a.wait(|o| o.stacks[0] == Item::Empty).await;
        tokio::time::sleep(Duration::from_millis(35)).await;
    }
    a.send(place_recipe(0, 1, false)).await;
    a.wait(|o| o.stacks[0].id() == 1060).await;
    a.send(item_click(a.observe().revision, 0, 0, 1)).await;
    a.wait(|o| o.stacks[0] == Item::Empty && o.stacks.iter().any(|s| s.id() == 1060))
        .await;
    a.send(place_recipe(0, 2, false)).await;
    a.wait(|o| o.stacks[0].id() == 405).await;
    a.send(item_click(a.observe().revision, 0, 0, 1)).await;
    a.wait(|o| o.stacks[0] == Item::Empty && o.stacks.iter().any(|s| s.id() == 405))
        .await;

    // Place crafting table at [8, 64, 7] and open it.
    let table = [8, 64, 7];
    let table_slot = equip_item(&a, 405).await;
    a.send(vec![0x36, 0, table_slot]).await;
    let s = next_seq();
    a.send(item_place_face([8, 63, 7], 1, s)).await;
    a.wait(|o| o.blocks.get(&table) == Some(&Material::CraftingTable.state()))
        .await;
    let prev_menu = a.observe().menu;
    let s = next_seq();
    a.send(item_place_face(table, 1, s)).await;
    a.wait(|o| o.menu != prev_menu && o.menu_type == 12 && o.menu_stacks.len() == 46)
        .await;

    // In crafting table: unpack iron_block (34), unpack diamond_block x2 (36),
    // compact coal_block (31) + unpack (32) + re-compact coal_block (31),
    // craft furnace (6), chest x2 (8), oak_door x3 (30),
    // diamond_pickaxe (20), iron_helmet (22), diamond_chestplate (27).
    let win = a.observe().menu.unwrap();
    async fn craft_in_table(client: &Client, win: i32, recipe: i32, expected_id: i32) {
        client.send(place_recipe(win, recipe, false)).await;
        client.wait(|o| o.menu_stacks[0].id() == expected_id).await;
        client
            .send(menu_click(win, client.observe().menu_revision, 0, 0, 1))
            .await;
        client.wait(|o| o.menu_stacks[0] == Item::Empty).await;
        tokio::time::sleep(Duration::from_millis(65)).await;
    }
    craft_in_table(&a, win, 34, 1018).await;
    craft_in_table(&a, win, 36, 1012).await;
    craft_in_table(&a, win, 36, 1012).await;
    craft_in_table(&a, win, 31, 112).await;
    craft_in_table(&a, win, 32, 1010).await;
    craft_in_table(&a, win, 31, 112).await;
    craft_in_table(&a, win, 6, Item::Furnace.id()).await;
    craft_in_table(&a, win, 8, Item::Chest.id()).await;
    craft_in_table(&a, win, 8, Item::Chest.id()).await;
    craft_in_table(&a, win, 30, Item::OakDoor.id()).await;
    craft_in_table(&a, win, 20, Item::DiamondPickaxe.id()).await;
    craft_in_table(&a, win, 22, Item::IronHelmet.id()).await;
    craft_in_table(&a, win, 27, Item::DiamondChestplate.id()).await;
    a.send(vec![0x13, win as u8]).await;
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Verify all crafted items exist in personal inventory before placing/equipping.
    a.wait(|o| {
        o.stacks.iter().any(|s| s.id() == Item::CoalBlock.id())
            && o.stacks.iter().any(|s| s.id() == Item::Furnace.id())
            && o.stacks
                .iter()
                .any(|s| s.id() == Item::Chest.id() && s.count() >= 2)
            && o.stacks
                .iter()
                .any(|s| s.id() == Item::OakDoor.id() && s.count() == 3)
            && o.stacks.iter().any(|s| s.id() == Item::DiamondPickaxe.id())
            && o.stacks.iter().any(|s| s.id() == Item::IronHelmet.id())
            && o.stacks
                .iter()
                .any(|s| s.id() == Item::DiamondChestplate.id())
    })
    .await;

    // Equip IronHelmet and DiamondChestplate via Action::Use (right-click item).
    tokio::time::sleep(Duration::from_millis(150)).await;
    let helmet_slot = equip_item(&a, Item::IronHelmet.id()).await;
    a.send(vec![0x36, 0, helmet_slot]).await;
    a.send(use_item(0, next_seq())).await;
    a.wait(|o| o.stacks[5].id() == Item::IronHelmet.id()).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let chestplate_slot = equip_item(&a, Item::DiamondChestplate.id()).await;
    a.send(vec![0x36, 0, chestplate_slot]).await;
    a.send(use_item(0, next_seq())).await;
    a.wait(|o| o.stacks[6].id() == Item::DiamondChestplate.id())
        .await;
    b.wait(|o| {
        o.armor.get(&1) == Some(&[0, 0, Item::DiamondChestplate.id(), Item::IronHelmet.id()])
    })
    .await;

    // Place directional chests across yaws 180 (north -> facing=south 5550) and 90 (west -> facing=east 5562).
    tokio::time::sleep(Duration::from_millis(100)).await;
    let chest_slot = equip_item(&a, Item::Chest.id()).await;
    a.send(vec![0x36, 0, chest_slot]).await;
    let chest_s = [7, 64, 7];
    let chest_e = [9, 64, 7];
    a.send(move_look([8.5, 64., 8.5], 180., 0.)).await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    a.send(item_place_face([7, 63, 7], 1, next_seq())).await;
    a.wait(|o| o.blocks.get(&chest_s) == Some(&Material::chest_facing(0).state()))
        .await;
    a.send(move_look([8.5, 64., 8.5], 90., 0.)).await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    a.send(item_place_face([9, 63, 7], 1, next_seq())).await;
    a.wait(|o| o.blocks.get(&chest_e) == Some(&Material::chest_facing(3).state()))
        .await;

    // Place directional furnace looking West (yaw = 90 -> facing=east 6890), load coal_block + cobblestone.
    let furn_pos = [9, 64, 6];
    let furn_slot = equip_item(&a, Item::Furnace.id()).await;
    a.send(vec![0x36, 0, furn_slot]).await;
    a.send(move_look([8.5, 64., 8.5], 90., 0.)).await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    a.send(item_place_face([9, 63, 6], 1, next_seq())).await;
    a.wait(|o| o.blocks.get(&furn_pos) == Some(&Material::furnace_facing(3).state()))
        .await;
    assert_eq!(Material::furnace_facing(3).state(), 6890);

    let prev_menu = a.observe().menu;
    a.send(item_place_face(furn_pos, 1, next_seq())).await;
    a.wait(|o| o.menu != prev_menu && o.menu_type == 14 && o.menu_stacks.len() == 39)
        .await;
    let fwin = a.observe().menu.unwrap();
    let put_in_furnace = |item_id: i32, dest_slot: i16, one: bool| {
        let client = &a;
        async move {
            let src = client.observe().menu_stacks[3..]
                .iter()
                .position(|s| s.id() == item_id)
                .unwrap()
                + 3;
            client
                .send(menu_click(
                    fwin,
                    client.observe().menu_revision,
                    src as i16,
                    0,
                    0,
                ))
                .await;
            client.wait(|o| o.menu_cursor.id() == item_id).await;
            client
                .send(menu_click(
                    fwin,
                    client.observe().menu_revision,
                    dest_slot,
                    if one { 1 } else { 0 },
                    0,
                ))
                .await;
            tokio::time::sleep(Duration::from_millis(35)).await;
            if one && client.observe().menu_cursor != Item::Empty {
                client
                    .send(menu_click(
                        fwin,
                        client.observe().menu_revision,
                        src as i16,
                        0,
                        0,
                    ))
                    .await;
                client.wait(|o| o.menu_cursor == Item::Empty).await;
            } else {
                client.wait(|o| o.menu_cursor == Item::Empty).await;
            }
        }
    };
    put_in_furnace(Item::CoalBlock.id(), 1, false).await;
    put_in_furnace(62, 0, true).await;
    // Lit state of facing=east furnace 6890 is 6889, and coal_block burn_total is 16000!
    a.wait(|o| o.menu_properties[1] == 16000 && o.blocks.get(&furn_pos) == Some(&6889))
        .await;
    // Smelt cobblestone -> stone (1), raw_gold -> gold_ingot (1022), raw_copper -> copper_ingot (1020)
    // using the still-burning coal_block fuel (furnace cooks sequentially when we swap input).
    // Wait until stone (1) finishes (~10s), pull it out, smelt raw_gold + raw_copper.
    let take_output = |expected_id: i32| {
        let client = &a;
        async move {
            tokio::time::timeout(Duration::from_secs(14), async {
                while client.observe().menu_stacks[2].id() != expected_id {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            })
            .await
            .unwrap();
            client
                .send(menu_click(fwin, client.observe().menu_revision, 2, 0, 1))
                .await;
            client
                .wait(|o| {
                    o.menu_stacks[2] == Item::Empty
                        && o.menu_stacks.iter().any(|s| s.id() == expected_id)
                })
                .await;
        }
    };
    take_output(1).await;
    put_in_furnace(1021, 0, false).await;
    take_output(1022).await;
    put_in_furnace(1019, 0, false).await;
    take_output(1020).await;
    a.send(vec![0x13, fwin as u8]).await;
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Walk around chest/wall to [12.4, 64.0, 7.5], look South (yaw = 0 -> facing=south dir=0), and place oak_door at [12, 64..65, 8].
    let door_slot = equip_item(&a, Item::OakDoor.id()).await;
    a.send(vec![0x36, 0, door_slot]).await;
    for pos in [[10.4, 64., 8.5], [10.4, 64., 7.5], [12.4, 64., 7.5]] {
        a.send(move_look(pos, 0., 0.)).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    a.send(item_place_face(door_floor, 1, next_seq())).await;
    let closed_lower = Material::oak_door(0, true, false, false);
    let closed_upper = Material::oak_door(0, false, false, false);
    let open_lower = Material::oak_door(0, true, false, true);
    let open_upper = Material::oak_door(0, false, false, true);
    a.wait(|o| {
        o.blocks.get(&door_pos) == Some(&closed_lower.state())
            && o.blocks.get(&door_top) == Some(&closed_upper.state())
    })
    .await;

    // Closed door blocks movement into [12, 64, 8].
    let teleports_before = a.observe().teleports;
    a.send(move_look([12.4, 64., 7.9], 0., 0.)).await;
    a.wait(|o| o.teleports > teleports_before).await;
    assert!(a.observe().position[2] <= 7.70001);

    // Right-click lower half toggles both halves open & plays door open sound; player walks through.
    a.send(item_place_face(door_pos, 2, next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&door_pos) == Some(&open_lower.state())
            && o.blocks.get(&door_top) == Some(&open_upper.state())
            && o.sounds
                .get("minecraft:block.wooden_door.open")
                .copied()
                .unwrap_or(0)
                >= 1
    })
    .await;
    let teleports_open = a.observe().teleports;
    for z in [7.9, 8.3, 8.7] {
        a.send(move_look([12.4, 64., z], 0., 0.)).await;
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    assert_eq!(a.observe().teleports, teleports_open);

    // Step back outside and close door with door close sound.
    for z in [8.3, 7.9, 7.5] {
        a.send(move_look([12.4, 64., z], 0., 0.)).await;
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    a.send(item_place_face(door_top, 2, next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&door_pos) == Some(&closed_lower.state())
            && o.blocks.get(&door_top) == Some(&closed_upper.state())
            && o.sounds
                .get("minecraft:block.wooden_door.close")
                .copied()
                .unwrap_or(0)
                >= 1
    })
    .await;

    // Verify SMOLWS06 save & restart preserves chest facings, furnace facing, and oak door state.
    assert!(!a.stop().await.server_closed);
    assert!(!b.stop().await.server_closed);
    store.checkpoint(&service).await.unwrap();
    server.stop().await;
    drop(store);

    let (service, _store) = fresh();
    let server = Server::serve_service(Arc::clone(&service), 1, false).await;
    let a = Client::stationary(server.address).await;
    a.wait(|o| {
        o.blocks.get(&chest_s) == Some(&Material::chest_facing(0).state())
            && o.blocks.get(&chest_e) == Some(&Material::chest_facing(3).state())
            && o.blocks.get(&furn_pos) == Some(&Material::furnace_facing(3).furnace_lit_state())
            && o.blocks.get(&door_pos) == Some(&closed_lower.state())
            && o.blocks.get(&door_top) == Some(&closed_upper.state())
    })
    .await;

    // Mine obsidian live with DiamondPickaxe -> drops obsidian (394), and mine floor under door -> support-pop drops oak_door!
    for pos in [[10.4, 64., 7.5], [10.4, 64., 8.5], [9.5, 64., 9.8]] {
        a.send(move_look(pos, 0., 0.)).await;
        tokio::time::sleep(Duration::from_millis(45)).await;
    }
    let dia_pick_slot = equip_item(&a, Item::DiamondPickaxe.id()).await;
    a.send(vec![0x36, 0, dia_pick_slot]).await;
    let s0 = next_seq();
    let s1 = next_seq();
    a.send(item_dig(0, obsidian_pos, s0)).await;
    a.wait(|o| o.block_acks.contains(&s0)).await;
    tokio::time::sleep(Duration::from_millis(9500)).await;
    a.send(item_dig(3, obsidian_pos, s1)).await;
    a.wait(|o| o.blocks.get(&obsidian_pos) == Some(&0) && o.items.values().any(|i| i.id() == 394))
        .await;

    // Break upper half of oak_door -> removes both halves and drops 1 oak_door.
    for pos in [[10.4, 64., 8.5], [10.4, 64., 7.5], [12.4, 64., 7.5]] {
        a.send(move_look(pos, 0., 0.)).await;
        tokio::time::sleep(Duration::from_millis(45)).await;
    }
    let s0 = next_seq();
    let s1 = next_seq();
    a.send(item_dig(0, door_top, s0)).await;
    a.wait(|o| o.block_acks.contains(&s0)).await;
    tokio::time::sleep(Duration::from_millis(4600)).await;
    a.send(item_dig(3, door_top, s1)).await;
    a.wait(|o| {
        o.blocks.get(&door_pos) == Some(&0)
            && o.blocks.get(&door_top) == Some(&0)
            && o.items.values().any(|i| i.id() == Item::OakDoor.id())
    })
    .await;

    // Place a second door from hotbar, then break supporting floor block -> atomically pops both halves as 1 oak_door drop!
    let door_slot2 = equip_item(&a, Item::OakDoor.id()).await;
    a.send(vec![0x36, 0, door_slot2]).await;
    for pos in [[10.4, 64., 8.5], [10.4, 64., 7.5], [12.4, 64., 7.5]] {
        a.send(move_look(pos, 0., 0.)).await;
        tokio::time::sleep(Duration::from_millis(45)).await;
    }
    a.send(item_place_face(door_floor, 1, next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&door_pos) == Some(&closed_lower.state())
            && o.blocks.get(&door_top) == Some(&closed_upper.state())
    })
    .await;
    let dia_pick_slot = equip_item(&a, Item::DiamondPickaxe.id()).await;
    a.send(vec![0x36, 0, dia_pick_slot]).await;
    let s0 = next_seq();
    let s1 = next_seq();
    a.send(item_dig(0, door_floor, s0)).await;
    a.wait(|o| o.block_acks.contains(&s0)).await;
    tokio::time::sleep(Duration::from_millis(320)).await;
    a.send(item_dig(3, door_floor, s1)).await;
    a.wait(|o| {
        o.blocks.get(&door_floor) == Some(&0)
            && o.blocks.get(&door_pos) == Some(&0)
            && o.blocks.get(&door_top) == Some(&0)
            && o.items.values().any(|i| i.id() == Item::OakDoor.id())
    })
    .await;

    assert!(!a.stop().await.server_closed);
    server.stop().await;
    drop(_store);
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn door_toggles_while_player_inside_block_and_menu_shift_and_drag_clicks_succeed() {
    use crate::gameplay::{InventoryPolicy, ItemConfig};
    use wire::pvp::Item;

    let base = terrain_fixture();
    let mut service =
        Service::with_terrain_instances(1, WorldProfile::builder(), base, [8.5, 64., 8.5]).unwrap();
    service
        .configure_items(ItemConfig {
            policy: InventoryPolicy::ItemsKeep,
            per_world: 256,
            ..Default::default()
        })
        .unwrap();
    service.configure_crafting(true).unwrap();
    let service = Arc::new(service);
    let world = service.default_world().unwrap();

    let door_pos = [10, 64, 8];
    let door_top = [10, 65, 8];
    let table = [7, 64, 8];
    let closed_lower = Material::oak_door(0, true, false, false);
    let closed_upper = Material::oak_door(0, false, false, false);
    let open_lower = Material::oak_door(0, true, false, true);
    let open_upper = Material::oak_door(0, false, false, true);
    let stone_spots: Vec<[i32; 3]> = (5..=12).map(|x| [x, 64, 6]).collect();
    let mut edits = vec![
        (table, Material::CraftingTable),
        (door_pos, closed_lower),
        (door_top, closed_upper),
        ([9, 64, 8], Material::Stone),
        ([9, 65, 8], Material::Stone),
        ([11, 64, 8], Material::Stone),
        ([11, 65, 8], Material::Stone),
        (
            [6, 64, 7],
            Material::parse("minecraft:oak_log", None).unwrap(),
        ),
    ];
    for p in &stone_spots {
        edits.push((*p, Material::Stone));
    }
    service.worlds.edit_terrain(world, edits).await.unwrap();

    let server = Server::serve_service(Arc::clone(&service), 1, false).await;
    let a = Client::stationary(server.address).await;
    a.wait(|o| {
        o.recipe_count == Some(73)
            && o.blocks.get(&door_pos) == Some(&closed_lower.state())
            && o.blocks.get(&table) == Some(&Material::CraftingTable.state())
    })
    .await;

    let move_pos = |pos: [f64; 3]| {
        let mut p = login::Encoder::new(0x1e);
        for v in pos {
            p.raw(&v.to_be_bytes());
        }
        p.byte(1);
        p.finish()
    };

    // Walk inside the [10, 64, 8] door block cell from South side ([9.5, 7.5] -> [10.5, 7.5] -> [10.5, 8.5]).
    // Actually walk via z=9.5 ([8.5, 9.5] -> [10.65, 9.5] -> [10.65, 8.5]) so the player's AABB overlaps
    // BOTH [10, 64, 8] full cube AND the open door leaf [10.8125..11.0]!
    for pos in [
        [8.5, 64., 9.5],
        [9.5, 64., 9.5],
        [10.65, 64., 9.5],
        [10.65, 64., 8.5],
    ] {
        a.send(move_pos(pos)).await;
        tokio::time::sleep(Duration::from_millis(45)).await;
    }

    // Bug 2 fix: right-click door while player stands inside the door block -> opens and closes cleanly!
    let mut seq = 0i32;
    let mut next_seq = || {
        seq += 1;
        seq
    };
    a.send(item_place_face(door_pos, 2, next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&door_pos) == Some(&open_lower.state())
            && o.blocks.get(&door_top) == Some(&open_upper.state())
            && o.sounds
                .get("minecraft:block.wooden_door.open")
                .copied()
                .unwrap_or(0)
                >= 1
    })
    .await;
    a.send(item_place_face(door_pos, 2, next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&door_pos) == Some(&closed_lower.state())
            && o.blocks.get(&door_top) == Some(&closed_upper.state())
            && o.sounds
                .get("minecraft:block.wooden_door.close")
                .copied()
                .unwrap_or(0)
                >= 1
    })
    .await;

    // Crouching with empty hands still toggles the door while inside the block!
    a.send(vec![0x36, 0, 8]).await;
    a.send(vec![0x2b, 32]).await;
    tokio::time::sleep(Duration::from_millis(40)).await;
    a.send(item_place_face(door_pos, 2, next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&door_pos) == Some(&open_lower.state())
            && o.sounds
                .get("minecraft:block.wooden_door.open")
                .copied()
                .unwrap_or(0)
                >= 2
    })
    .await;
    a.send(vec![0x2b, 0]).await;

    // Step back out to spawn area and mine 8 stone + 1 oak_log to craft chest + furnace.
    for pos in [[10.65, 64., 9.5], [8.5, 64., 9.5], [8.5, 64., 8.5]] {
        a.send(move_pos(pos)).await;
        tokio::time::sleep(Duration::from_millis(45)).await;
    }
    a.send(vec![0x36, 0, 1]).await;
    for pos in &stone_spots {
        let s0 = next_seq();
        let s1 = next_seq();
        a.send(item_dig(0, *pos, s0)).await;
        a.wait(|o| o.block_acks.contains(&s0)).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        a.send(item_dig(3, *pos, s1)).await;
        a.wait(|o| o.blocks.get(pos) == Some(&0)).await;
    }
    let log_pos = [6, 64, 7];
    let s0 = next_seq();
    let s1 = next_seq();
    a.send(item_dig(0, log_pos, s0)).await;
    a.wait(|o| o.block_acks.contains(&s0)).await;
    tokio::time::sleep(Duration::from_millis(3050)).await;
    a.send(item_dig(3, log_pos, s1)).await;
    a.wait(|o| o.blocks.get(&log_pos) == Some(&0)).await;

    tokio::time::sleep(Duration::from_millis(550)).await;
    // A walkable path: vanilla movement validation reverts a move whose
    // collision path is blocked (the crafting table at [7, 64, 8]).
    for pos in [
        [8.5, 64., 7.5],
        [6.5, 64., 7.5],
        [6.5, 64., 6.5],
        [9.5, 64., 6.5],
        [11.5, 64., 6.5],
        [8.5, 64., 8.5],
    ] {
        a.send(move_pos(pos)).await;
        tokio::time::sleep(Duration::from_millis(75)).await;
    }
    a.wait(|o| {
        o.stacks.iter().any(|s| s.id() == 62 && s.count() >= 9)
            && o.stacks.iter().any(|s| s.id() == 163 && s.count() >= 5)
    })
    .await;

    // Bug 1 fix in Crafting Table: craft 8 planks, chest, and furnace; also test kind=5 right-drag on grid!
    let prev_menu = a.observe().menu;
    a.send(item_place_face(table, 1, next_seq())).await;
    a.wait(|o| o.menu != prev_menu && o.menu_type == 12 && o.menu_stacks.len() == 46)
        .await;
    let cwin = a.observe().menu.unwrap();
    for recipe in [0, 0] {
        a.send(place_recipe(cwin, recipe, false)).await;
        a.wait(|o| o.menu_stacks[0].id() == 63).await;
        a.send(menu_click(cwin, a.observe().menu_revision, 0, 0, 1))
            .await;
        a.wait(|o| o.menu_stacks[0] == Item::Empty).await;
    }
    for (recipe, expected) in [(8, Item::Chest.id()), (6, Item::Furnace.id())] {
        a.send(place_recipe(cwin, recipe, false)).await;
        a.wait(|o| o.menu_stacks[0].id() == expected).await;
        a.send(menu_click(cwin, a.observe().menu_revision, 0, 0, 1))
            .await;
        a.wait(|o| o.menu_stacks[0] == Item::Empty).await;
    }
    // Right-drag white wool (slot 42 in table window) onto grid slots 1 and 2 via kind=5 with pipelined state=0!
    let wool_menu_slot = 10
        + a.observe().menu_stacks[10..]
            .iter()
            .position(|s| s.id() == 250)
            .unwrap();
    a.send(menu_click(
        cwin,
        a.observe().menu_revision,
        wool_menu_slot as i16,
        0,
        0,
    ))
    .await;
    a.wait(|o| o.menu_cursor.id() == 250).await;
    // Actually pick up stone(1+) or oak_log stack with >=2 items so right-drag across 2 slots is tested.
    a.send(menu_click(
        cwin,
        a.observe().menu_revision,
        wool_menu_slot as i16,
        0,
        0,
    ))
    .await;
    a.wait(|o| o.menu_cursor == Item::Empty).await;
    let log_menu_slot = 10
        + a.observe().menu_stacks[10..]
            .iter()
            .position(|s| s.id() == 163 && s.count() >= 2)
            .unwrap();
    let log_total = a.observe().menu_stacks[log_menu_slot].count();
    a.sequence(vec![
        menu_click(cwin, 0, log_menu_slot as i16, 0, 0),
        menu_click(cwin, 0, -999, 4, 5),
        menu_click(cwin, 0, 1, 5, 5),
        menu_click(cwin, 0, 2, 5, 5),
        menu_click(cwin, 0, -999, 6, 5),
        menu_click(cwin, 0, log_menu_slot as i16, 0, 0),
    ])
    .await;
    a.wait(|o| {
        o.menu_cursor == Item::Empty
            && o.menu_stacks[1] == Item::named("minecraft:oak_log", 1).unwrap()
            && o.menu_stacks[2] == Item::named("minecraft:oak_log", 1).unwrap()
            && o.menu_stacks[log_menu_slot].count() == log_total - 2
    })
    .await;
    // Verify pipelined shift-left & shift-right move inventory items INTO the 3x3 grid and back out.
    let crev = a.observe().menu_revision;
    let wool_menu_slot = 10
        + a.observe().menu_stacks[10..]
            .iter()
            .position(|s| s.id() == 250)
            .unwrap();
    a.sequence(vec![
        menu_click(cwin, crev, wool_menu_slot as i16, 0, 1),
        menu_click(cwin, crev, log_menu_slot as i16, 1, 1),
    ])
    .await;
    a.wait(|o| {
        o.menu_stacks[wool_menu_slot] == Item::Empty
            && o.menu_stacks[log_menu_slot] == Item::Empty
            && o.menu_stacks[3].id() == 250
            && o.menu_stacks[1].count() == log_total - 1
    })
    .await;
    a.sequence(vec![
        menu_click(cwin, crev, 3, 0, 1),
        menu_click(cwin, crev, 1, 1, 1),
    ])
    .await;
    a.wait(|o| {
        o.menu_stacks[3] == Item::Empty
            && o.menu_stacks[1] == Item::Empty
            && o.menu_stacks[10..].iter().any(|s| s.id() == 250)
    })
    .await;
    a.send(vec![0x13, cwin as u8]).await;
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Place chest at [8, 64, 7] and furnace at [9, 64, 7].
    let chest_pos = [8, 64, 7];
    let furn_pos = [9, 64, 7];
    let chest_hotbar = equip_item(&a, Item::Chest.id()).await;
    a.send(vec![0x36, 0, chest_hotbar]).await;
    a.send(item_place_face([8, 63, 7], 1, next_seq())).await;
    a.wait(|o| {
        o.blocks
            .get(&chest_pos)
            .is_some_and(|id| Material::from_state(*id).is_some_and(Material::is_chest))
    })
    .await;
    let furn_hotbar = equip_item(&a, Item::Furnace.id()).await;
    a.send(vec![0x36, 0, furn_hotbar]).await;
    a.send(item_place_face([9, 63, 7], 1, next_seq())).await;
    a.wait(|o| {
        o.blocks
            .get(&furn_pos)
            .is_some_and(|id| Material::from_state(*id).is_some_and(Material::is_furnace))
    })
    .await;

    // Test pipelined shift-left (button=0, kind=1) & shift-right (button=1, kind=1) with SAME revision in chest!
    let prev_menu = a.observe().menu;
    a.send(item_place_face(chest_pos, 1, next_seq())).await;
    a.wait(|o| o.menu != prev_menu && o.menu_type == 2 && o.menu_stacks.len() == 63)
        .await;
    let w_chest = a.observe().menu.unwrap();
    let rev = a.observe().menu_revision;
    let wool_chest_slot = 27
        + a.observe().menu_stacks[27..]
            .iter()
            .position(|s| s.id() == 250)
            .unwrap();
    let log_chest_slot = 27
        + a.observe().menu_stacks[27..]
            .iter()
            .position(|s| s.id() == 163)
            .unwrap();
    a.sequence(vec![
        menu_click(w_chest, rev, wool_chest_slot as i16, 0, 1),
        menu_click(w_chest, rev, log_chest_slot as i16, 1, 1),
        menu_click(w_chest, rev, 0, 1, 1),
    ])
    .await;
    a.wait(|o| {
        o.menu_stacks[0] == Item::Empty
            && o.menu_stacks[1].id() == 163
            && o.menu_stacks[27..].iter().any(|s| s.id() == 250)
    })
    .await;
    a.send(menu_click(w_chest, rev, 1, 0, 1)).await;
    a.wait(|o| {
        o.menu_stacks[1] == Item::Empty && o.menu_stacks[27..].iter().any(|s| s.id() == 163)
    })
    .await;
    a.send(vec![0x13, w_chest as u8]).await;
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Test pipelined shift-click in furnace: cobblestone -> INPUT, then dual-role oak_log -> FUEL!
    let prev_menu = a.observe().menu;
    a.send(item_place_face(furn_pos, 1, next_seq())).await;
    a.wait(|o| o.menu != prev_menu && o.menu_type == 14 && o.menu_stacks.len() == 39)
        .await;
    let w_furn = a.observe().menu.unwrap();
    let rev = a.observe().menu_revision;
    let cobble_fslot = 3 + a.observe().menu_stacks[3..]
        .iter()
        .position(|s| s.id() == 62)
        .unwrap();
    let log_fslot = 3 + a.observe().menu_stacks[3..]
        .iter()
        .position(|s| s.id() == 163)
        .unwrap();
    a.sequence(vec![
        menu_click(w_furn, rev, cobble_fslot as i16, 0, 1),
        menu_click(w_furn, rev, log_fslot as i16, 1, 1),
    ])
    .await;
    a.wait(|o| {
        o.menu_stacks[0].id() == 62 && o.menu_stacks[1].id() == 163 && o.menu_properties[1] == 300
    })
    .await;
    a.send(vec![0x13, w_furn as u8]).await;

    assert!(!a.stop().await.server_closed);
    let (_, n) = server.stop().await;
    assert_eq!(n.protocol_errors, 0);
}

fn grant_items(service: &Service, client: &Client, items: &[(usize, wire::pvp::Item)]) {
    let entity = client.observe().self_entity;
    let game = service.worlds.test_game(entity).unwrap();
    let mut g = game.lock().unwrap();
    for &(slot, item) in items {
        g.inventory.slots[slot] = item;
    }
    g.inventory.changed();
}

async fn sync_slot(client: &Client, hotbar: u8) {
    let other = if hotbar == 0 { 1 } else { 0 };
    client.send(vec![0x36, 0, other]).await;
    client.send(vec![0x36, 0, hotbar]).await;
}

fn move_pos_on_ground(pos: [f64; 3], ground: bool) -> Vec<u8> {
    let mut p = login::Encoder::new(0x1e);
    for v in pos {
        p.raw(&v.to_be_bytes());
    }
    p.byte(u8::from(ground));
    p.finish()
}

fn move_pos_rot(pos: [f64; 3], yaw: f32, pitch: f32, ground: bool) -> Vec<u8> {
    let mut p = login::Encoder::new(0x1f);
    for v in pos {
        p.raw(&v.to_be_bytes());
    }
    p.raw(&yaw.to_be_bytes());
    p.raw(&pitch.to_be_bytes());
    p.byte(u8::from(ground));
    p.finish()
}

fn item_use(hand: i32, sequence: i32) -> Vec<u8> {
    let mut p = login::Encoder::new(0x43);
    p.varint(hand);
    p.varint(sequence);
    p.raw(&0.0f32.to_be_bytes());
    p.raw(&0.0f32.to_be_bytes());
    p.finish()
}

/// Reads one compound payload (after its tag id) and returns its
/// `translate`, or the first nested one (`sendFailure` wrapper's sibling).
fn probe_translate_key(r: &mut Reader<'_>) -> String {
    fn skip(r: &mut Reader<'_>, ty: u8, keys: &mut [Option<String>; 2], depth: u8) {
        match ty {
            1 => drop(r.take(1).unwrap()),
            2 => drop(r.take(2).unwrap()),
            3 | 5 => drop(r.take(4).unwrap()),
            4 | 6 => drop(r.take(8).unwrap()),
            7 | 11 | 12 => {
                let n = i32::from_be_bytes(r.take(4).unwrap().try_into().unwrap()) as usize;
                let width = match ty {
                    7 => 1,
                    11 => 4,
                    _ => 8,
                };
                r.take(n * width).unwrap();
            }
            8 => {
                let len = u16::from_be_bytes(r.take(2).unwrap().try_into().unwrap());
                r.take(len as usize).unwrap();
            }
            9 => {
                let et = r.take(1).unwrap()[0];
                let n = i32::from_be_bytes(r.take(4).unwrap().try_into().unwrap());
                for _ in 0..n {
                    skip(r, et, keys, depth + 1);
                }
            }
            10 => loop {
                let t = r.take(1).unwrap()[0];
                if t == 0 {
                    break;
                }
                let len = u16::from_be_bytes(r.take(2).unwrap().try_into().unwrap());
                let name = r.take(len as usize).unwrap().to_vec();
                if t == 8 && name == b"translate" {
                    let len = u16::from_be_bytes(r.take(2).unwrap().try_into().unwrap());
                    let value = String::from_utf8(r.take(len as usize).unwrap().to_vec()).unwrap();
                    let slot = &mut keys[usize::from(depth > 0)];
                    if slot.is_none() {
                        *slot = Some(value);
                    }
                } else {
                    skip(r, t, keys, depth + 1);
                }
            },
            _ => panic!("unexpected NBT tag {ty}"),
        }
    }
    let mut keys = [None, None];
    skip(r, 10, &mut keys, 0);
    let [root, nested] = keys;
    root.or(nested).unwrap_or_default()
}

/// Gamemaster commands require operator status (vanilla permission
/// levels): grants every online probe player OWNERS (4) through
/// `Service::grant_operator` and waits for the EntityEvent 28 echo.
async fn op_all(service: &Service, clients: &[&Client]) {
    for t in service.commands.ops.online() {
        service.grant_operator(&t.name, 4).unwrap();
    }
    for c in clients {
        c.wait(|o| o.permission == Some(4)).await;
    }
}

fn send_command(cmd: &str) -> Vec<u8> {
    let mut p = login::Encoder::new(0x07);
    p.string(cmd);
    p.finish()
}

#[tokio::test]
async fn building_blocks_interactive_fences_ladders_lanterns_and_bed_night_skip() {
    use crate::gameplay::{InventoryPolicy, ItemConfig};
    use smolmc_world::{SlabHalf, SlabKind};
    use wire::pvp::Item;

    let mut service = Service::with_terrain_instances(
        1,
        WorldProfile::builder(),
        terrain_fixture(),
        [8.5, 64., 8.5],
    )
    .unwrap();
    service
        .configure_items(ItemConfig {
            policy: InventoryPolicy::ItemsKeep,
            per_world: 256,
            ..Default::default()
        })
        .unwrap();
    service.configure_crafting(true).unwrap();
    let service = Arc::new(service);
    let world = service.default_world().unwrap();
    service
        .worlds
        .edit_terrain(
            world,
            vec![
                ([12, 64, 8], Material::Stone),
                ([6, 66, 8], Material::Stone),
                ([9, 64, 10], Material::Stone),
            ],
        )
        .await
        .unwrap();

    let server = Server::serve_service(Arc::clone(&service), 1, false).await;
    let a = Client::stationary(server.address).await;
    a.wait(|o| {
        o.recipe_count == Some(73) && o.blocks.get(&[12, 64, 8]) == Some(&Material::Stone.state())
    })
    .await;

    grant_items(
        &service,
        &a,
        &[
            (36, Item::new(Item::OakSlab.id(), 4, 0).unwrap()),
            (37, Item::new(Item::OakTrapdoor.id(), 2, 0).unwrap()),
            (38, Item::new(Item::OakFence.id(), 2, 0).unwrap()),
            (39, Item::new(Item::OakFenceGate.id(), 2, 0).unwrap()),
            (40, Item::new(Item::Ladder.id(), 2, 0).unwrap()),
            (41, Item::new(Item::Lantern.id(), 4, 0).unwrap()),
            (42, Item::WhiteBed),
            (43, Item::IronPickaxe),
            (44, Item::IronAxe),
        ],
    );
    sync_slot(&a, 0).await;
    a.wait(|o| o.stacks.get(36).map(|s| s.id()) == Some(Item::OakSlab.id()))
        .await;

    let mut seq = 0i32;
    let mut next_seq = || {
        seq += 1;
        seq
    };

    // 1. Slabs: bottom + double merge + 2x slab drop.
    let slab_pos = [10, 64, 8];
    a.send(item_place_face([10, 63, 8], 1, next_seq())).await;
    let bottom_slab = Material::slab_state(SlabKind::Oak, SlabHalf::Bottom);
    a.wait(|o| o.blocks.get(&slab_pos) == Some(&bottom_slab.state()))
        .await;
    a.send(item_place_face(slab_pos, 1, next_seq())).await;
    let double_slab = Material::slab_state(SlabKind::Oak, SlabHalf::Double);
    a.wait(|o| o.blocks.get(&slab_pos) == Some(&double_slab.state()))
        .await;
    a.send(vec![0x36, 0, 8]).await; // IronAxe
    a.send(item_dig(0, slab_pos, next_seq())).await;
    tokio::time::sleep(Duration::from_millis(650)).await;
    a.send(item_dig(3, slab_pos, next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&slab_pos) == Some(&0)
            && o.items
                .values()
                .any(|s| s.id() == Item::OakSlab.id() && s.count() == 2)
    })
    .await;

    // 2. Trapdoor placed & toggled closed -> open.
    let trap_pos = [11, 64, 8];
    a.send(vec![0x36, 0, 1]).await;
    a.send(item_place_face([11, 63, 8], 1, next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&trap_pos).is_some_and(|s| {
            Material::from_state(*s)
                .is_some_and(|m| m.is_oak_trapdoor() && !m.is_oak_trapdoor_open())
        })
    })
    .await;
    a.send(item_place_face(trap_pos, 1, next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&trap_pos).is_some_and(|s| {
            Material::from_state(*s)
                .is_some_and(|m| m.is_oak_trapdoor() && m.is_oak_trapdoor_open())
        })
    })
    .await;

    // 3. Fence auto-connects East to [9, 64, 10] Stone, and disconnects when Stone breaks.
    let fence_pos = [8, 64, 10];
    a.send(vec![0x36, 0, 2]).await;
    a.send(item_place_face([8, 63, 10], 1, next_seq())).await;
    let connected = Material::oak_fence(false, true, false, false);
    a.wait(|o| o.blocks.get(&fence_pos) == Some(&connected.state()))
        .await;
    a.send(vec![0x36, 0, 7]).await; // IronPickaxe
    a.send(item_dig(0, [9, 64, 10], next_seq())).await;
    tokio::time::sleep(Duration::from_millis(850)).await;
    a.send(item_dig(3, [9, 64, 10], next_seq())).await;
    let disconnected = Material::oak_fence(false, false, false, false);
    a.wait(|o| {
        o.blocks.get(&[9, 64, 10]) == Some(&0)
            && o.blocks.get(&fence_pos) == Some(&disconnected.state())
    })
    .await;

    // 4. Fence gate connects East/West when facing North (yaw=0 -> dir=0) and toggles.
    a.send(move_pos_rot([8.5, 64., 8.5], 0., 0., true)).await;
    tokio::time::sleep(Duration::from_millis(40)).await;
    let gate_pos = [7, 64, 10];
    let connected_gate = Material::oak_fence(false, false, false, true);
    a.send(vec![0x36, 0, 3]).await;
    a.send(item_place_face([7, 63, 10], 1, next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&fence_pos) == Some(&connected_gate.state())
            && o.blocks.get(&gate_pos).is_some_and(|s| {
                Material::from_state(*s)
                    .is_some_and(|m| m.is_oak_fence_gate() && !m.is_oak_fence_gate_open())
            })
    })
    .await;
    a.send(item_place_face(gate_pos, 1, next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&gate_pos).is_some_and(|s| {
            Material::from_state(*s)
                .is_some_and(|m| m.is_oak_fence_gate() && m.is_oak_fence_gate_open())
        })
    })
    .await;

    // 5. Ladder & hanging lantern + support-pop + level-15 block light!
    a.send(vec![0x36, 0, 4]).await;
    a.send(item_place_face([12, 64, 8], 2, next_seq())).await;
    a.wait(|o| o.blocks.get(&[12, 64, 7]) == Some(&Material::ladder_facing(2).state()))
        .await;
    a.send(vec![0x36, 0, 5]).await;
    a.send(item_place_face([6, 66, 8], 0, next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&[6, 65, 8]) == Some(&Material::HangingLantern.state())
            && o.block_light_at([6, 65, 8]) == 15
    })
    .await;
    a.send(vec![0x36, 0, 7]).await;
    a.send(item_dig(0, [6, 66, 8], next_seq())).await;
    tokio::time::sleep(Duration::from_millis(850)).await;
    a.send(item_dig(3, [6, 66, 8], next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&[6, 65, 8]) == Some(&0)
            && o.block_light_at([6, 65, 8]) == 0
            && o.items.values().any(|s| s.id() == Item::Lantern.id())
    })
    .await;

    // 6. 2-block white bed placement + /time set night + bed night skip + hand swing!
    let bed_foot = [10, 64, 6];
    let bed_head = [10, 64, 7];
    a.send(move_pos_rot([8.5, 64., 8.5], 0., 0., true)).await;
    tokio::time::sleep(Duration::from_millis(40)).await;
    a.send(vec![0x36, 0, 6]).await;
    a.send(item_place_face([10, 63, 6], 1, next_seq())).await;
    a.wait(|o| {
        o.blocks
            .get(&bed_foot)
            .is_some_and(|s| Material::from_state(*s).is_some_and(Material::is_white_bed))
            && o.blocks
                .get(&bed_head)
                .is_some_and(|s| Material::from_state(*s).is_some_and(Material::is_white_bed))
    })
    .await;
    op_all(&server.service, &[&a]).await;
    a.send(send_command("time set night")).await;
    a.wait(|o| o.day_time == Some(13000)).await;
    let swings_before = a.observe().swings;
    a.send(item_place_face(bed_head, 1, next_seq())).await;
    // Vanilla sleep (`ServerPlayer.startSleepInBed`): the spawn message,
    // the swing and pose SLEEPING; 101 ticks later the lone sleeper skips
    // the night to the next multiple of 24000 and wakes up.
    a.wait(|o| {
        o.swings > swings_before
            && o.sleeping_poses.contains(&2)
            && o.system_messages
                .iter()
                .any(|m| m.contains("block.minecraft.set_spawn"))
    })
    .await;
    timeout(Duration::from_secs(10), async {
        while !a
            .observe()
            .day_time
            .is_some_and(|t| t > 13000 && t % 24000 == 0)
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("night skipped after 101 ticks");
    a.wait(|o| o.wake_ups > 0 && o.sleeping_poses.last() == Some(&0))
        .await;

    assert!(!a.stop().await.server_closed);
    let (_, n) = server.stop().await;
    assert_eq!(n.protocol_errors, 0);
}

#[tokio::test]
async fn survival_fall_damage_hunger_eating_and_natural_regen() {
    use crate::gameplay::{InventoryPolicy, ItemConfig};
    use wire::pvp::Item;

    let mut service = Service::with_terrain_instances(
        1,
        WorldProfile::builder(),
        terrain_fixture(),
        [8.5, 64., 8.5],
    )
    .unwrap();
    service
        .configure_items(ItemConfig {
            policy: InventoryPolicy::ItemsKeep,
            per_world: 256,
            ..Default::default()
        })
        .unwrap();
    service.configure_crafting(true).unwrap();
    let service = Arc::new(service);
    let world = service.default_world().unwrap();
    let bed_pos = [12, 64, 8];
    let bed_head = [12, 64, 9];
    service
        .worlds
        .edit_terrain(
            world,
            vec![
                ([10, 64, 7], Material::Stone),
                ([10, 65, 7], Material::Stone),
                ([10, 66, 7], Material::Stone),
                ([10, 67, 7], Material::Stone),
                ([10, 68, 7], Material::Stone),
                ([10, 69, 7], Material::Stone),
                ([10, 64, 8], Material::ladder_facing(0)),
                ([10, 65, 8], Material::ladder_facing(0)),
                ([10, 66, 8], Material::ladder_facing(0)),
                ([10, 67, 8], Material::ladder_facing(0)),
                ([10, 68, 8], Material::ladder_facing(0)),
                ([10, 69, 8], Material::ladder_facing(0)),
                (bed_pos, Material::white_bed(0, false)),
                (bed_head, Material::white_bed(0, true)),
            ],
        )
        .await
        .unwrap();

    let server = Server::serve_service(Arc::clone(&service), 1, false).await;
    let a = Client::stationary(server.address).await;
    a.wait(|o| o.recipe_count == Some(73) && o.food == Some(20))
        .await;

    let iron_chest = Item::named("minecraft:iron_chestplate", 1).unwrap();
    grant_items(
        &service,
        &a,
        &[
            (6, iron_chest),
            (36, Item::new(Item::Apple.id(), 4, 0).unwrap()),
            (37, Item::new(Item::GoldenApple.id(), 1, 0).unwrap()),
        ],
    );
    sync_slot(&a, 0).await;

    // 1. Exact 26.3 fall damage boundaries (saturation=0 so fast regen doesn't mask deltas):
    //    3.0 and 3.99 blocks deal 0; 4.0 blocks deals 1.0 (0.5 heart).
    {
        let entity = a.observe().self_entity;
        let g = service.worlds.test_game(entity).unwrap();
        g.lock().unwrap().saturation = 0.0;
    }
    a.send(move_pos_on_ground([8.5, 67.0, 8.5], false)).await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    a.send(move_pos_on_ground([8.5, 64.0, 8.5], true)).await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    a.send(move_pos_on_ground([8.5, 67.99, 8.5], false)).await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    a.send(move_pos_on_ground([8.5, 64.0, 8.5], true)).await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    assert_eq!(a.observe().health, Some(20.0));

    a.send(move_pos_on_ground([8.5, 68.0, 8.5], false)).await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    a.send(move_pos_on_ground([8.5, 64.0, 8.5], true)).await;
    a.wait(|o| o.health == Some(19.0)).await;

    // 1b. Wait past 10-tick iframe, then climb ladder to y=70, fall 6 blocks -> 3.0 damage (19 -> 16) bypassing iron armor.
    tokio::time::sleep(Duration::from_millis(550)).await;
    a.send(move_pos_on_ground([10.5, 65.0, 8.5], false)).await;
    a.send(move_pos_on_ground([10.5, 70.0, 8.5], false)).await;
    a.send(move_pos_on_ground([8.5, 70.0, 8.5], false)).await;
    a.send(move_pos_on_ground([8.5, 67.0, 8.5], false)).await;
    a.send(move_pos_on_ground([8.5, 64.0, 8.5], true)).await;
    a.wait(|o| o.health == Some(16.0)).await;

    // 2. Ladder resets fall distance cleanly (no damage).
    a.send(move_pos_on_ground([10.5, 69.0, 8.5], false)).await;
    a.send(move_pos_on_ground([10.5, 64.0, 8.5], true)).await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert_eq!(a.observe().health, Some(16.0));

    // 3. Lower food -> eat Apple (1.6s) -> food=20 & natural regen ticks up!
    {
        let entity = a.observe().self_entity;
        let g = service.worlds.test_game(entity).unwrap();
        let mut g = g.lock().unwrap();
        g.food = 17;
        g.saturation = 0.0;
    }
    a.send(item_use(0, 1)).await;
    a.wait(|o| o.finish_uses >= 1 && o.food == Some(20) && o.health.is_some_and(|h| h >= 17.0))
        .await;

    // 4. Fall onto bed from 10 blocks -> halved to 5 -> floor(5-3)=2 damage + eat GoldenApple heals +4 HP.
    let before_bed = a.observe().health.unwrap();
    tokio::time::sleep(Duration::from_millis(60)).await;
    a.send(move_pos_on_ground([12.5, 70.0, 8.5], false)).await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    a.send(move_pos_on_ground([12.5, 74.5625, 8.5], false))
        .await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    a.send(move_pos_on_ground([12.5, 69.5, 8.5], false)).await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    a.send(move_pos_on_ground([12.5, 64.5625, 8.5], true)).await;
    a.wait(|o| {
        o.health
            .is_some_and(|h| (before_bed - h - 2.0).abs() < 0.01)
    })
    .await;

    a.send(vec![0x36, 0, 1]).await; // GoldenApple
    a.send(item_use(0, 2)).await;
    a.wait(|o| o.finish_uses >= 2 && o.health.is_some_and(|h| h >= 18.0))
        .await;

    assert!(!a.stop().await.server_closed);
    let (_, n) = server.stop().await;
    assert_eq!(n.protocol_errors, 0);
}

#[tokio::test]
async fn shield_blocking_axe_cooldown_and_bow_arrow_combat() {
    use crate::gameplay::{InventoryPolicy, ItemConfig};
    use wire::pvp::Item;

    let mut service = Service::with_terrain_instances(
        1,
        WorldProfile::builder(),
        terrain_fixture(),
        [8.5, 64., 8.5],
    )
    .unwrap();
    service
        .configure_pvp(gameplay::Config {
            enabled: true,
            spawn: [8.5, 64., 8.5],
        })
        .unwrap();
    service
        .configure_items(ItemConfig {
            policy: InventoryPolicy::ItemsKeep,
            per_world: 256,
            ..Default::default()
        })
        .unwrap();
    service.configure_crafting(true).unwrap();
    let service = Arc::new(service);
    let world = service.default_world().unwrap();
    let wall = [8, 65, 13];
    service
        .worlds
        .edit_terrain(
            world,
            vec![(wall, Material::Stone), ([8, 64, 13], Material::Stone)],
        )
        .await
        .unwrap();

    let server = Server::serve_service(Arc::clone(&service), 1, false).await;
    let a = Client::stationary(server.address).await;
    let b = Client::stationary(server.address).await;
    a.wait(|o| o.entities.len() == 1 && o.recipe_count == Some(73))
        .await;
    b.wait(|o| o.entities.len() == 1 && o.recipe_count == Some(73))
        .await;

    grant_items(
        &service,
        &a,
        &[
            (36, Item::IronSword),
            (37, Item::IronAxe),
            (38, Item::Bow),
            (39, Item::new(Item::Arrow.id(), 4, 0).unwrap()),
        ],
    );
    grant_items(&service, &b, &[(36, Item::Shield)]);
    sync_slot(&a, 0).await;
    sync_slot(&b, 0).await;
    b.wait(|o| o.stacks[36].id() == Item::Shield.id()).await;

    // Position b at z=10.5 facing North (yaw=180) towards a at z=8.5 facing South (yaw=0).
    a.send(move_pos_rot([8.5, 64., 8.5], 0., 0., true)).await;
    b.send(move_pos_rot([8.5, 64., 10.5], 180., 0., true)).await;
    tokio::time::sleep(Duration::from_millis(60)).await;

    let b_id = *a.observe().entities.keys().next().unwrap();
    let mut attack = login::Encoder::new(1);
    attack.varint(b_id);
    let attack_b = attack.finish();

    // 1. Shield block after 250ms blocks IronSword frontal hit.
    b.send(item_use(0, 1)).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    a.send(attack_b.clone()).await;
    b.wait(|o| {
        o.sounds
            .get("minecraft:item.shield.block")
            .copied()
            .unwrap_or(0)
            >= 1
    })
    .await;
    assert_eq!(b.observe().health, Some(20.0));

    // 2. IronAxe disables shield for 5s (100 ticks) via cooldown 0x16, then sword hurts b.
    tokio::time::sleep(Duration::from_millis(650)).await;
    a.send(vec![0x36, 0, 1]).await;
    a.send(attack_b.clone()).await;
    b.wait(|o| {
        o.cooldowns
            .iter()
            .any(|(g, t)| g == "minecraft:shield" && *t == 100)
    })
    .await;
    assert_eq!(b.observe().health, Some(20.0));

    tokio::time::sleep(Duration::from_millis(650)).await;
    a.send(vec![0x36, 0, 0]).await;
    a.send(attack_b).await;
    b.wait(|o| o.health.is_some_and(|h| h < 20.0)).await;
    let health_after_sword = b.observe().health.unwrap();

    // 3. Draw bow & shoot b -> arrow spawns and deals damage.
    a.send(vec![0x36, 0, 2]).await;
    a.send(item_use(0, 2)).await;
    tokio::time::sleep(Duration::from_millis(900)).await;
    a.send(item_dig(6, [0, 0, 0], 3)).await;
    a.wait(|o| o.sim_spawns.contains(&wire::pvp::ENTITY_ARROW))
        .await;
    b.wait(|o| o.health.is_some_and(|h| h < health_after_sword))
        .await;

    // 4. Move b aside, shoot into wall [8, 65, 13], walk over & pick up stuck arrow!
    b.send(move_pos_rot([12.5, 64., 10.5], 0., 0., true)).await;
    a.send(move_pos_rot([8.5, 64., 10.5], 0., 0., true)).await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    a.send(item_use(0, 4)).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    a.send(item_dig(6, [0, 0, 0], 5)).await;
    tokio::time::sleep(Duration::from_millis(650)).await;
    let arrow_count_before = a
        .observe()
        .stacks
        .iter()
        .filter(|s| s.id() == Item::Arrow.id())
        .map(|s| i32::from(s.count()))
        .sum::<i32>();
    a.send(move_pos_rot([8.5, 64., 12.5], 0., 0., true)).await;
    a.wait(|o| {
        o.pickups >= 1
            || o.stacks
                .iter()
                .filter(|s| s.id() == Item::Arrow.id())
                .map(|s| i32::from(s.count()))
                .sum::<i32>()
                > arrow_count_before
    })
    .await;

    assert!(!a.stop().await.server_closed);
    assert!(!b.stop().await.server_closed);
    let (_, n) = server.stop().await;
    assert_eq!(n.protocol_errors, 0);
}

#[tokio::test]
async fn gravity_sand_gravel_flint_and_tnt_chain_explosion() {
    use crate::gameplay::{InventoryPolicy, ItemConfig};
    use wire::pvp::Item;

    let mut service = Service::with_terrain_instances(
        1,
        WorldProfile::builder(),
        terrain_fixture(),
        [8.5, 64., 8.5],
    )
    .unwrap();
    service
        .configure_items(ItemConfig {
            policy: InventoryPolicy::ItemsKeep,
            per_world: 256,
            ..Default::default()
        })
        .unwrap();
    service.configure_crafting(true).unwrap();
    let service = Arc::new(service);
    let world = service.default_world().unwrap();
    let obsidian = Material::parse("minecraft:obsidian", None).unwrap();
    service
        .worlds
        .edit_terrain(
            world,
            vec![
                ([9, 66, 8], Material::Stone),
                ([10, 66, 8], Material::Stone),
                ([11, 66, 8], Material::Stone),
                ([11, 64, 8], Material::Torch),
                ([12, 64, 8], Material::Gravel),
                ([7, 64, 8], Material::Tnt),
                ([6, 64, 8], Material::Tnt),
                ([7, 64, 9], obsidian),
            ],
        )
        .await
        .unwrap();

    let server = Server::serve_service(Arc::clone(&service), 1, false).await;
    let a = Client::stationary(server.address).await;
    a.wait(|o| {
        o.recipe_count == Some(73) && o.blocks.get(&[7, 64, 8]) == Some(&Material::Tnt.state())
    })
    .await;

    let sand = Item::named("minecraft:sand", 4).unwrap();
    grant_items(
        &service,
        &a,
        &[
            (36, sand),
            (37, Item::new(Item::Gravel.id(), 2, 0).unwrap()),
            (38, Item::IronShovel),
            (39, Item::FlintAndSteel),
            (40, Item::Chest),
            (41, Item::IronPickaxe),
            (42, Item::Torch),
            (43, Item::OakFence),
        ],
    );
    sync_slot(&a, 0).await;
    a.wait(|o| o.stacks[36].id() == sand.id()).await;

    let mut seq = 0i32;
    let mut next_seq = || {
        seq += 1;
        seq
    };

    // 1. Place 2-high Sand stack [10, 67, 8] + [10, 68, 8] with WallTorch [10, 67, 7] & OakFence [9, 67, 8],
    //    plus Gravel above [11, 66, 8] -> [11, 67, 8].
    a.send(item_place_face([10, 66, 8], 1, next_seq())).await;
    a.wait(|o| o.blocks.get(&[10, 67, 8]) == Some(&Material::Sand.state()))
        .await;
    a.send(item_place_face([10, 67, 8], 1, next_seq())).await;
    a.wait(|o| o.blocks.get(&[10, 68, 8]) == Some(&Material::Sand.state()))
        .await;
    a.send(vec![0x36, 0, 6]).await; // Torch -> attach WallTorchNorth to [10, 67, 8]
    a.send(item_place_face([10, 67, 8], 2, next_seq())).await;
    a.wait(|o| o.blocks.get(&[10, 67, 7]) == Some(&Material::WallTorchNorth.state()))
        .await;
    a.send(vec![0x36, 0, 7]).await; // OakFence on [9, 66, 8] -> connects East to Sand [10, 67, 8]
    a.send(item_place_face([9, 66, 8], 1, next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&[9, 67, 8]) == Some(&Material::oak_fence(false, true, false, false).state())
    })
    .await;
    a.send(vec![0x36, 0, 1]).await;
    a.send(item_place_face([11, 66, 8], 1, next_seq())).await;
    a.wait(|o| o.blocks.get(&[11, 67, 8]) == Some(&Material::Gravel.state()))
        .await;

    // Trigger both falls by breaking support stones underneath with IronPickaxe!
    a.send(vec![0x36, 0, 5]).await;
    a.send(item_dig(0, [10, 66, 8], next_seq())).await;
    tokio::time::sleep(Duration::from_millis(1000)).await;
    a.send(item_dig(3, [10, 66, 8], next_seq())).await;
    a.wait(|o| o.blocks.get(&[10, 66, 8]) == Some(&0)).await;
    a.send(item_dig(0, [11, 66, 8], next_seq())).await;
    tokio::time::sleep(Duration::from_millis(1000)).await;
    a.send(item_dig(3, [11, 66, 8], next_seq())).await;

    // Both stacked Sands settle at [10, 64, 8] & [10, 65, 8]; WallTorch pops; OakFence disconnects; Gravel drops on Torch!
    a.wait(|o| {
        o.blocks.get(&[10, 64, 8]) == Some(&Material::Sand.state())
            && o.blocks.get(&[10, 65, 8]) == Some(&Material::Sand.state())
            && o.blocks.get(&[10, 67, 7]) == Some(&0)
            && o.blocks.get(&[9, 67, 8])
                == Some(&Material::oak_fence(false, false, false, false).state())
            && o.items.values().any(|i| i.id() == Item::Torch.id())
            && o.items.values().any(|i| i.id() == Item::Gravel.id())
    })
    .await;

    // 2. Gravel + IronShovel drops Flint!
    a.send(vec![0x36, 0, 2]).await;
    a.send(item_dig(0, [12, 64, 8], next_seq())).await;
    tokio::time::sleep(Duration::from_millis(250)).await;
    a.send(item_dig(3, [12, 64, 8], next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&[12, 64, 8]) == Some(&0)
            && o.items.values().any(|i| i.id() == Item::Flint.id())
    })
    .await;

    // 3. Place protected Chest at [8, 64, 9], ignite TNT at [7, 64, 8] -> chain ignites [6, 64, 8], preserves Obsidian + Chest!
    a.send(vec![0x36, 0, 4]).await;
    a.send(item_place_face([8, 63, 9], 1, next_seq())).await;
    a.wait(|o| {
        o.blocks
            .get(&[8, 64, 9])
            .is_some_and(|s| Material::from_state(*s).is_some_and(Material::is_chest))
    })
    .await;
    a.send(vec![0x36, 0, 3]).await;
    a.send(item_place_face([7, 64, 8], 1, next_seq())).await;
    a.wait(|o| {
        !o.tnt_fuses.is_empty()
            && o.stacks[39].damage() == 1
            && o.sounds
                .get("minecraft:entity.tnt.primed")
                .copied()
                .unwrap_or(0)
                >= 1
    })
    .await;

    // Wait up to 6s cleanly for primary + chain TNT detonation!
    tokio::time::timeout(Duration::from_secs(6), async {
        while a.observe().explosions.len() < 2 {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    let o = a.observe();
    assert_eq!(o.blocks.get(&[7, 63, 8]), Some(&0));
    assert_eq!(o.blocks.get(&[6, 64, 8]), Some(&0));
    assert_eq!(o.blocks.get(&[7, 64, 9]), Some(&obsidian.state()));
    assert!(o.blocks.get(&[8, 64, 9]).is_some_and(|s| *s != 0));
    assert!(o.items.values().any(|i| i.id() == 62)); // TNT crater drops cobblestone from exploded stone

    assert!(!a.stop().await.server_closed);
    let (_, n) = server.stop().await;
    assert_eq!(n.protocol_errors, 0);
}

#[tokio::test]
async fn fluids_buckets_fire_drowning_farming_and_double_chests() {
    use crate::gameplay::{InventoryPolicy, ItemConfig};
    use wire::pvp::Item;

    let obsidian = Material::parse("minecraft:obsidian", None).unwrap();
    let stone = Material::Stone;
    let mut service = Service::with_terrain_instances(
        1,
        WorldProfile::builder(),
        terrain_fixture(),
        [8.5, 64., 8.5],
    )
    .unwrap();
    service
        .configure_pvp(gameplay::Config {
            enabled: true,
            spawn: [8.5, 64., 8.5],
        })
        .unwrap();
    service
        .configure_items(ItemConfig {
            policy: InventoryPolicy::ItemsKeep,
            ..Default::default()
        })
        .unwrap();
    service.configure_crafting(true).unwrap();
    let service = Arc::new(service);
    let world = service.default_world().unwrap();
    let mut setup_edits = vec![
        ([14, 64, 2], Material::lava(0)),
        ([14, 63, 2], stone),
        ([13, 64, 2], Material::Air),
        ([12, 64, 2], Material::Air),
        ([11, 64, 2], obsidian),
        ([12, 64, 1], obsidian),
        ([13, 64, 1], obsidian),
        ([14, 64, 1], obsidian),
        ([12, 64, 3], obsidian),
        ([13, 64, 3], obsidian),
        ([14, 64, 3], obsidian),
        ([15, 64, 2], obsidian),
        ([10, 63, 12], Material::Dirt),
        ([11, 63, 12], Material::water(0)),
        ([13, 63, 12], Material::GrassBlock),
    ];
    for x in 3..=5 {
        for z in 3..=5 {
            for y in 61..=63 {
                setup_edits.push((
                    [x, y, z],
                    if x == 4 && z == 4 {
                        Material::water(0)
                    } else {
                        obsidian
                    },
                ));
            }
        }
    }
    service
        .worlds
        .edit_terrain(world, setup_edits)
        .await
        .unwrap();
    let server = Server::serve_service(service.clone(), 1, false).await;
    let a = Client::stationary(server.address).await;
    a.wait(|o| o.health == Some(20.0)).await;

    let mut iron_hoe = Item::named("minecraft:iron_hoe", 1).unwrap();
    iron_hoe = Item::new(iron_hoe.id(), 1, 0).unwrap();
    grant_items(
        &service,
        &a,
        &[
            (36, Item::WaterBucket),
            (37, Item::FlintAndSteel),
            (38, iron_hoe),
            (39, Item::WheatSeeds.with_count(4)),
            (40, Item::BoneMeal.with_count(8)),
            (41, Item::OakSapling),
            (42, Item::Chest.with_count(2)),
        ],
    );
    sync_slot(&a, 0).await;
    a.wait(|o| o.stacks[36].id() == Item::WaterBucket.id())
        .await;

    let mut seq = 0i32;
    let mut next_seq = || {
        seq += 1;
        seq
    };

    let use_bucket = |sequence| {
        let mut packet = login::Encoder::new(0x43);
        packet.varint(0);
        packet.varint(sequence);
        packet.raw(&0.0_f32.to_be_bytes());
        packet.raw(&90.0_f32.to_be_bytes());
        packet.finish()
    };
    // The stock client first tries block use, then uses the held bucket with
    // the aim carried by the separate item-use packet.
    a.send(move_pos_rot([12.5, 65.4, 2.5], 0.0, 0.0, false))
        .await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    let block_use = next_seq();
    a.send(item_place_face([12, 63, 2], 1, block_use)).await;
    a.wait(|o| o.block_acks.contains(&block_use)).await;
    assert_eq!(a.observe().stacks[36], Item::WaterBucket);
    a.send(use_bucket(next_seq())).await;
    a.wait(|o| {
        o.stacks[36].id() == Item::Bucket.id()
            && o.blocks.get(&[12, 64, 2]) == Some(&Material::water(0).state())
    })
    .await;
    tokio::time::timeout(Duration::from_secs(3), async {
        while a.observe().blocks.get(&[14, 64, 2]) != Some(&obsidian.state()) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();

    a.send(use_bucket(next_seq())).await;
    a.wait(|o| {
        o.stacks[36].id() == Item::WaterBucket.id() && o.blocks.get(&[12, 64, 2]) == Some(&0)
    })
    .await;

    a.wait(|o| o.blocks.get(&[13, 64, 2]) == Some(&0)).await;

    // 2. FlintAndSteel fire at [9, 64, 8], then punch extinguish
    a.send(move_pos_on_ground([8.5, 65.4, 8.5], false)).await;
    a.send(move_pos_on_ground([8.5, 64.0, 8.5], true)).await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    a.send(vec![0x36, 0, 1]).await;
    a.send(item_place_face([9, 63, 8], 1, next_seq())).await;
    a.wait(|o| o.blocks.get(&[9, 64, 8]) == Some(&Material::Fire.state()))
        .await;
    a.send(item_dig(0, [9, 64, 8], next_seq())).await;
    a.wait(|o| o.blocks.get(&[9, 64, 8]) == Some(&0)).await;

    // 3. Farming: Hoe till Dirt -> FarmlandWet, plant WheatSeeds, BoneMeal to stage 7, BoneMeal OakSapling -> Oak tree!
    a.send(move_pos_on_ground([11.5, 64.0, 10.5], true)).await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    a.send(vec![0x36, 0, 2]).await;
    a.send(item_place_face([10, 63, 12], 1, next_seq())).await;
    a.wait(|o| o.blocks.get(&[10, 63, 12]) == Some(&Material::FarmlandWet.state()))
        .await;

    a.send(vec![0x36, 0, 3]).await;
    a.send(item_place_face([10, 63, 12], 1, next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&[10, 64, 12]) == Some(&Material::wheat(0).state())
            && o.swings == 1
            && o.sounds.contains_key("minecraft:item.crop.plant")
    })
    .await;

    a.send(vec![0x36, 0, 4]).await;
    for _ in 0..4 {
        a.send(item_place_face([10, 64, 12], 1, next_seq())).await;
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
    a.wait(|o| {
        o.blocks.get(&[10, 64, 12]) == Some(&Material::wheat(7).state())
            && o.swings >= 3
            && o.sounds.contains_key("minecraft:item.bone_meal.use")
    })
    .await;

    // Break mature wheat -> Wheat + WheatSeeds
    a.send(item_dig(0, [10, 64, 12], next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&[10, 64, 12]) == Some(&0)
            && o.items.values().any(|i| i.id() == Item::Wheat.id())
            && o.items.values().any(|i| i.id() == Item::WheatSeeds.id())
    })
    .await;

    // Sapling + BoneMeal -> OakLog + OakLeaves
    a.send(vec![0x36, 0, 5]).await;
    a.send(item_place_face([13, 63, 12], 1, next_seq())).await;
    a.wait(|o| o.blocks.get(&[13, 64, 12]) == Some(&Material::OakSapling.state()))
        .await;
    a.send(vec![0x36, 0, 4]).await;
    a.send(item_place_face([13, 64, 12], 1, next_seq())).await;
    a.wait(|o| o.blocks.get(&[13, 64, 12]) == Some(&Material::OakLog.state()))
        .await;

    // 4. Double Chests: place two adjacent chests -> open 54-slot generic_9x6 (90 window slots) -> break one reverts partner
    a.send(move_pos_on_ground([7.5, 64.0, 8.5], true)).await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    a.send(vec![0x36, 0, 6]).await;
    a.send(item_place_face([6, 63, 8], 1, next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&[6, 64, 8]).is_some_and(|s| {
            Material::from_state(*s)
                .and_then(Material::chest_type_dir)
                .is_some()
        })
    })
    .await;
    // Sneak-place against the west face with the player's facing changed.
    a.send(move_pos_rot([7.5, 64.0, 8.5], 90.0, 0.0, true))
        .await;
    a.send(vec![0x2b, 32]).await;
    a.send(item_place_face([6, 64, 8], 4, next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&[5, 64, 8]).is_some_and(|s| {
            Material::from_state(*s)
                .and_then(Material::chest_type_dir)
                .is_some_and(|(_, ty)| ty != 0)
        }) && o.blocks.get(&[6, 64, 8]).is_some_and(|s| {
            Material::from_state(*s)
                .and_then(Material::chest_type_dir)
                .is_some_and(|(_, ty)| ty != 0)
        })
    })
    .await;
    a.send(vec![0x2b, 0]).await;
    a.send(item_place_face([5, 64, 8], 1, next_seq())).await;
    a.wait(|o| o.menu.is_some() && o.menu_type == 5 && o.menu_stacks.len() == 90)
        .await;
    // Close chest menu & break [5, 64, 8] with axe/hand
    let w_chest = a.observe().menu.unwrap();
    a.send(vec![0x13, w_chest as u8]).await;
    a.wait(|o| o.sounds.get("minecraft:block.chest.close") == Some(&2))
        .await;
    a.send(item_dig(0, [5, 64, 8], next_seq())).await;
    tokio::time::sleep(Duration::from_millis(3900)).await;
    a.send(item_dig(3, [5, 64, 8], next_seq())).await;
    a.wait(|o| {
        o.blocks.get(&[5, 64, 8]) == Some(&0)
            && o.blocks.get(&[6, 64, 8]).is_some_and(|s| {
                Material::from_state(*s)
                    .and_then(Material::chest_type_dir)
                    .is_some_and(|(_, ty)| ty == 0)
            })
    })
    .await;

    // 5. Drowning hazard test: walk above shaft [4.5, 64.5, 4.5], step down into water [4.5, 61.2, 4.5] -> health drops!
    a.send(move_pos_on_ground([4.5, 64.5, 4.5], false)).await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    a.send(move_pos_on_ground([4.5, 62.5, 4.5], false)).await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    a.send(move_pos_on_ground([4.5, 61.2, 4.5], false)).await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    {
        let entity = a.observe().self_entity;
        let g = service.worlds.test_game(entity).unwrap();
        g.lock().unwrap().air_supply = -15;
    }
    a.wait(|o| o.health.is_some_and(|h| h < 20.0)).await;

    let lava = [7, 64, 6];
    let water = [9, 64, 6];
    service
        .worlds
        .edit_terrain(
            world,
            vec![
                (lava, Material::lava(0)),
                (water, Material::water(0)),
                ([6, 64, 6], obsidian),
                ([7, 64, 5], obsidian),
                ([7, 64, 7], obsidian),
                ([8, 64, 6], obsidian),
            ],
        )
        .await
        .unwrap();
    a.wait(|o| o.blocks.get(&lava) == Some(&Material::lava(0).state()))
        .await;
    a.send(move_pos_on_ground([4.5, 65.1, 4.5], false)).await;
    tokio::time::sleep(Duration::from_millis(550)).await;
    let mut start_sprint = login::Encoder::new(0x2a);
    start_sprint.varint(a.observe().self_entity);
    start_sprint.varint(1);
    start_sprint.varint(0);
    a.send(start_sprint.finish()).await;
    let initial_health = a.observe().health.unwrap();
    a.send(move_pos_on_ground([7.5, 65.1, 6.5], false)).await;
    a.send(move_pos_on_ground([7.5, 64.0, 6.5], true)).await;
    a.wait(|o| {
        o.health.is_some_and(|h| h <= initial_health - 4.0)
            && o.living_flags
                .get(&o.self_entity)
                .is_some_and(|f| f & 9 == 9)
    })
    .await;
    // Move over the stone divider before entering the water.
    a.send(move_pos_on_ground([9.5, 65.1, 6.5], false)).await;
    a.send(move_pos_on_ground([9.5, 64.0, 6.5], true)).await;
    a.wait(|o| {
        o.living_flags
            .get(&o.self_entity)
            .is_some_and(|f| f & 9 == 8)
            && o.smoke == 0
            && o.sounds.get("minecraft:entity.generic.extinguish_fire") == Some(&1)
    })
    .await;

    assert!(!a.stop().await.server_closed);
    let (_, n) = server.stop().await;
    assert_eq!(n.protocol_errors, 0);
}

#[tokio::test]
async fn effects_potions_and_pvp_utility_projectiles() {
    use crate::gameplay::{InventoryPolicy, ItemConfig};
    use wire::pvp::{self, Item};

    let mut service = Service::with_terrain_instances(
        1,
        WorldProfile::builder(),
        terrain_fixture(),
        [8.5, 64., 8.5],
    )
    .unwrap();
    service
        .configure_pvp(gameplay::Config {
            enabled: true,
            spawn: [8.5, 64., 8.5],
        })
        .unwrap();
    service
        .configure_items(ItemConfig {
            policy: InventoryPolicy::ItemsKeep,
            ..Default::default()
        })
        .unwrap();
    service.configure_crafting(true).unwrap();
    let service = Arc::new(service);
    let server = Server::serve_service(service.clone(), 1, false).await;

    let a = Client::stationary(server.address).await;
    let b = Client::stationary(server.address).await;
    b.send(move_pos_rot([8.5, 64.0, 11.5], 180., 0., true))
        .await;
    a.wait(|o| !o.entities.is_empty()).await;

    grant_items(
        &service,
        &a,
        &[
            (36, Item::GoldenApple),
            (37, Item::Potion),       // strong_healing (set below)
            (38, Item::SplashPotion), // swiftness (set below)
            (39, Item::EnderPearl),
            (40, Item::Snowball),
            (41, Item::FishingRod),
            (42, Item::FireCharge),
        ],
    );
    {
        let e = a.observe().self_entity;
        let g = service.worlds.test_game(e).unwrap();
        let mut g = g.lock().unwrap();
        g.inventory.potion_kinds[37] = 25; // strong_healing: Instant Health II
        g.inventory.potion_kinds[38] = 13; // swiftness: Speed I SplashPotion
        g.health = 12.0;
    }
    sync_slot(&a, 0).await;
    a.wait(|o| o.stacks[36].id() == Item::GoldenApple.id())
        .await;

    // 1. Eat GoldenApple -> applies Regeneration II + Absorption I (4.0)
    a.send(item_use(0, 1)).await;
    a.wait(|o| {
        o.finish_uses >= 1
            && o.mob_effects.contains_key(&pvp::EFFECT_REGENERATION)
            && o.mob_effects.contains_key(&pvp::EFFECT_ABSORPTION)
            && (o.absorption - 4.0).abs() < 0.01
    })
    .await;

    // 2. Drink InstantHealth II Potion -> heals + consumes potion
    a.send(vec![0x36, 0, 1]).await;
    a.send(item_use(0, 2)).await;
    // S1-B (`5bd52bf`): the potion stack is always empty and the hand
    // becomes the glass-bottle remainder (`Items.POTION
    // .usingConvertsTo(GLASS_BOTTLE)`, Items.java:1571), so slot 37 now
    // carries the bottle instead of `Empty`.
    a.wait(|o| {
        o.finish_uses >= 2
            && o.stacks[37] == Item::named("minecraft:glass_bottle", 1).unwrap()
            && o.health.is_some_and(|h| h >= 19.0)
    })
    .await;

    // 3. Throw Speed SplashPotion straight down -> applies Speed to thrower & updates movement speed attribute
    a.send(move_pos_rot([8.5, 64.0, 8.5], 0., 85., true)).await;
    tokio::time::sleep(Duration::from_millis(40)).await;
    a.send(vec![0x36, 0, 2]).await;
    a.send(item_use(0, 3)).await;
    a.wait(|o| {
        o.mob_effects.contains_key(&pvp::EFFECT_SPEED)
            && o.movement_speed.is_some_and(|s| s > 0.11)
            && o.sounds
                .get("minecraft:entity.splash_potion.break")
                .copied()
                .unwrap_or(0)
                >= 1
    })
    .await;

    // 4. Aim at peer b (z=11.5 -> pitch=0, yaw=0) and throw Snowball -> triggers knockback velocity!
    a.send(move_pos_rot([8.5, 64.0, 8.5], 0., 0., true)).await;
    tokio::time::sleep(Duration::from_millis(40)).await;
    let vel_before = b.observe().velocities;
    a.send(vec![0x36, 0, 4]).await;
    a.send(item_use(0, 4)).await;
    b.wait(|o| o.velocities > vel_before).await;

    // 5. FishingRod cast & hook peer b -> reel pulls peer b!
    a.send(vec![0x36, 0, 5]).await;
    a.send(item_use(0, 5)).await;
    a.wait(|o| {
        o.sim_entities
            .values()
            .any(|&k| k == pvp::ENTITY_FISHING_BOBBER)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(250)).await;
    let vel_hook = b.observe().velocities;
    a.send(item_use(0, 6)).await;
    b.wait(|o| o.velocities > vel_hook).await;

    // 6. FireCharge straight toward z=11.5 -> explosion + fire block!
    let expl_before = a.observe().explosions.len();
    a.send(vec![0x36, 0, 6]).await;
    a.send(item_use(0, 7)).await;
    a.wait(|o| {
        o.explosions.len() > expl_before && o.blocks.values().any(|&s| s == Material::Fire.state())
    })
    .await;

    // 7. Throw EnderPearl straight forward/down -> teleports player + cooldown + 5.0 damage absorbed cleanly!
    a.send(move_pos_rot([8.5, 64.0, 8.5], 0., 35., true)).await;
    tokio::time::sleep(Duration::from_millis(40)).await;
    let tp_before = a.observe().teleports;
    a.send(vec![0x36, 0, 3]).await;
    a.send(item_use(0, 8)).await;
    a.wait(|o| {
        o.teleports > tp_before
            && o.cooldowns
                .iter()
                .any(|(k, t)| k == "minecraft:ender_pearl" && *t == 20)
            && o.sounds
                .get("minecraft:entity.player.teleport")
                .copied()
                .unwrap_or(0)
                >= 1
    })
    .await;

    assert!(!a.stop().await.server_closed);
    assert!(!b.stop().await.server_closed);
    let (_, n) = server.stop().await;
    assert_eq!(n.protocol_errors, 0);
}

#[tokio::test]
async fn mobs_spawn_ai_combat_and_zero_idle() {
    use crate::gameplay::{InventoryPolicy, ItemConfig};
    use wire::pvp::{self, Item};

    let mut service = Service::with_terrain_instances(
        1,
        WorldProfile::builder(),
        terrain_fixture(),
        [8.5, 64., 8.5],
    )
    .unwrap();
    service
        .configure_pvp(gameplay::Config {
            enabled: true,
            spawn: [8.5, 64., 8.5],
        })
        .unwrap();
    service
        .configure_items(ItemConfig {
            policy: InventoryPolicy::ItemsKeep,
            ..Default::default()
        })
        .unwrap();
    service.configure_crafting(true).unwrap();
    let service = Arc::new(service);
    service
        .worlds
        .edit_terrain(
            service.default_world().unwrap(),
            vec![
                ([10, 64, 8], Material::Stone),
                ([10, 65, 8], Material::Stone),
            ],
        )
        .await
        .unwrap();
    let server = Server::serve_service(service.clone(), 1, false).await;
    let a = Client::stationary(server.address).await;
    a.wait(|o| o.health == Some(20.0)).await;

    grant_items(
        &service,
        &a,
        &[
            (36, Item::IronSword),
            (37, Item::named("minecraft:cow_spawn_egg", 1).unwrap()),
            (38, Item::named("minecraft:creeper_spawn_egg", 1).unwrap()),
        ],
    );
    sync_slot(&a, 0).await;
    a.wait(|o| o.stacks[36].id() == Item::IronSword.id()).await;

    // Keep world at night so zombies/skeletons would not immediately despawn/burn unexpectedly,
    // and test Cow Spawn Egg at [9, 64, 8] -> right next to player.
    op_all(&server.service, &[&a]).await;
    a.send(send_command("time set night")).await;
    a.wait(|o| o.day_time == Some(13000)).await;

    // 1. Spawn Cow via Cow Spawn Egg -> consumed, Cow appears in sim_entities!
    a.send(vec![0x36, 0, 1]).await;
    a.send(item_place_face([9, 63, 8], 1, 1)).await;
    a.wait(|o| {
        o.stacks[37] == Item::Empty && o.sim_entities.values().any(|&k| k == pvp::ENTITY_COW)
    })
    .await;
    let cow_id = a
        .observe()
        .sim_entities
        .iter()
        .find_map(|(&id, &k)| (k == pvp::ENTITY_COW).then_some(id))
        .unwrap();

    // 2. Kill Cow with IronSword (6 dmg/hit + wait past 500ms iframe -> 2 hits kill 10 HP cow -> drops Beef!)
    let attack_entity = |eid: i32| {
        let mut p = login::Encoder::new(1);
        p.varint(eid);
        p.finish()
    };
    a.send(vec![0x36, 0, 0]).await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    a.send(attack_entity(cow_id)).await;
    a.wait(|o| {
        o.sounds
            .get("minecraft:entity.cow.hurt")
            .copied()
            .unwrap_or(0)
            >= 1
    })
    .await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    a.send(move_pos_on_ground([8.5, 65.15, 8.5], false)).await;
    a.send(move_pos_on_ground([8.5, 64.9, 8.5], false)).await;
    a.send(attack_entity(cow_id)).await;
    a.wait(|o| {
        o.death_animations.contains(&cow_id) && o.sim_entities.contains_key(&cow_id) && o.crits == 1
    })
    .await;
    a.send(move_pos_on_ground([8.5, 64.0, 8.5], true)).await;
    a.wait(|o| {
        !o.sim_entities.contains_key(&cow_id)
            && o.sounds
                .get("minecraft:entity.cow.death")
                .copied()
                .unwrap_or(0)
                >= 1
            && (o.items.values().any(|s| s.id() == Item::Beef.id())
                || o.stacks.iter().any(|s| s.id() == Item::Beef.id()))
    })
    .await;

    // 3. Spawn Creeper at [9, 64, 8] -> swells, plays primed, explodes crater + hurts player!
    a.send(vec![0x36, 0, 2]).await;
    a.send(item_place_face([9, 63, 8], 1, 2)).await;
    tokio::time::timeout(Duration::from_secs(5), async {
        while a.observe().explosions.is_empty()
            || a.observe()
                .sounds
                .get("minecraft:entity.creeper.primed")
                .copied()
                .unwrap_or(0)
                == 0
            || a.observe().health.unwrap_or(20.0) >= 20.0
        {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();

    // 4. Spawn another Cow via Zombie Spawn Egg? Use Pig egg test or disconnect -> zero idle!
    assert!(!a.stop().await.server_closed);
    let (_, n) = server.stop().await;
    assert_eq!(n.protocol_errors, 0);
}

#[tokio::test]
async fn pvp_off_allows_zombie_melee_but_blocks_player_melee() {
    use crate::gameplay::{InventoryPolicy, ItemConfig};
    use wire::pvp::{self, Item};

    let mut service = Service::with_terrain_instances(
        1,
        WorldProfile::builder(),
        terrain_fixture(),
        [8.5, 64., 8.5],
    )
    .unwrap();
    service
        .configure_pvp(gameplay::Config {
            enabled: false,
            spawn: [8.5, 64., 8.5],
        })
        .unwrap();
    service
        .configure_items(ItemConfig {
            policy: InventoryPolicy::ItemsClear,
            ..Default::default()
        })
        .unwrap();
    service.configure_crafting(true).unwrap();
    let service = Arc::new(service);
    let server = Server::serve_service(service.clone(), 1, false).await;
    let attacker = Client::stationary(server.address).await;
    attacker.wait(|o| o.health == Some(20.0)).await;
    op_all(&service, &[&attacker]).await;
    attacker.send(send_command("time set night")).await;
    attacker.wait(|o| o.day_time == Some(13000)).await;

    let egg = Item::named("minecraft:zombie_spawn_egg", 1).unwrap();
    grant_items(&service, &attacker, &[(36, Item::DiamondSword), (37, egg)]);
    sync_slot(&attacker, 1).await;
    attacker.wait(|o| o.stacks[37] == egg).await;
    attacker.send(item_place_face([9, 63, 8], 1, 1)).await;
    attacker
        .wait(|o| {
            o.sim_entities
                .values()
                .any(|&kind| kind == pvp::ENTITY_ZOMBIE)
        })
        .await;
    let zombie = attacker
        .observe()
        .sim_entities
        .into_iter()
        .find_map(|(id, kind)| (kind == pvp::ENTITY_ZOMBIE).then_some(id))
        .unwrap();
    let attack = |target| {
        let mut packet = login::Encoder::new(1);
        packet.varint(target);
        packet.finish()
    };
    sync_slot(&attacker, 0).await;
    for _ in 0..3 {
        tokio::time::sleep(Duration::from_millis(650)).await;
        let health = attacker.observe().entity_health[&zombie];
        attacker.sequence(vec![attack(zombie), vec![0x2e]]).await;
        attacker.wait(|o| o.entity_health[&zombie] < health).await;
    }
    attacker
        .wait(|o| o.death_animations.contains(&zombie))
        .await;

    let target = Client::stationary(server.address).await;
    target.wait(|o| o.health == Some(20.0)).await;
    let target_id = target.observe().self_entity;
    attacker.wait(|o| o.entities.contains_key(&target_id)).await;
    let swings = target.observe().swings;
    let attacks = service.metrics.snapshot().combat_attacks;
    attacker.sequence(vec![attack(target_id), vec![0x2e]]).await;
    target.wait(|o| o.swings > swings).await;
    assert_eq!(service.metrics.snapshot().combat_attacks, attacks);
    assert_eq!(target.observe().health, Some(20.0));

    assert!(!target.stop().await.server_closed);
    assert!(!attacker.stop().await.server_closed);
    assert_eq!(server.stop().await.1.protocol_errors, 0);
}

#[tokio::test]
async fn skeleton_draws_its_bow_shoots_past_its_own_hitbox_and_burns_in_daylight() {
    use crate::gameplay::{InventoryPolicy, ItemConfig};
    use wire::pvp::{self, Item};
    let mut service = Service::with_terrain_instances(
        1,
        WorldProfile::builder(),
        terrain_fixture(),
        [8.5, 64., 8.5],
    )
    .unwrap();
    service
        .configure_pvp(gameplay::Config {
            enabled: true,
            spawn: [8.5, 64., 8.5],
        })
        .unwrap();
    service
        .configure_items(ItemConfig {
            policy: InventoryPolicy::ItemsKeep,
            ..Default::default()
        })
        .unwrap();
    service.configure_crafting(true).unwrap();
    let service = Arc::new(service);
    let server = Server::serve_service(service.clone(), 1, false).await;
    let player = Client::stationary(server.address).await;
    player.wait(|o| o.health == Some(20.0)).await;
    op_all(&server.service, &[&player]).await;
    player.send(send_command("time set night")).await;
    player.wait(|o| o.day_time == Some(13000)).await;
    let egg = Item::named("minecraft:skeleton_spawn_egg", 1).unwrap();
    grant_items(&service, &player, &[(36, egg)]);
    sync_slot(&player, 0).await;
    player.wait(|o| o.stacks[36] == egg).await;
    player.send(item_place_face([11, 63, 8], 1, 1)).await;
    player
        .wait(|o| {
            o.sim_entities
                .values()
                .any(|&kind| kind == pvp::ENTITY_SKELETON)
        })
        .await;
    let id = player
        .observe()
        .sim_entities
        .into_iter()
        .find_map(|(id, kind)| (kind == pvp::ENTITY_SKELETON).then_some(id))
        .unwrap();
    player
        .wait(|o| {
            o.equipped
                .get(&id)
                .is_some_and(|equipped| equipped[0] == Item::Bow.id())
                && o.aggressive_mobs.contains(&id)
                && o.living_flags.get(&id) == Some(&1)
        })
        .await;
    player
        .wait(|o| {
            o.sounds.contains_key("minecraft:entity.skeleton.shoot")
                && o.sim_entities
                    .values()
                    .any(|&kind| kind == pvp::ENTITY_ARROW)
        })
        .await;
    // The first shot reaches the nearby player, leaving the shooter at full health.
    player
        .wait(|o| o.health.is_some_and(|health| health < 20.0))
        .await;
    assert_eq!(player.observe().entity_health.get(&id), Some(&20.0));

    // `time set noon` moves forward to the next noon
    // (`ClockTimeMarker.resolveTimeToMoveTo`), i.e. 30000 from 13000.
    player.send(send_command("time set noon")).await;
    player
        .wait(|o| o.day_time.is_some_and(|t| t % 24000 == 6000))
        .await;
    tokio::time::timeout(Duration::from_secs(12), async {
        loop {
            if player
                .observe()
                .entity_health
                .get(&id)
                .is_some_and(|&health| health < 20.0)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap();
    assert!(!player.stop().await.server_closed);
    let (_, counters) = server.stop().await;
    assert_eq!(counters.protocol_errors, 0);
}

#[tokio::test]
async fn server_ui_slash_commands_and_bridge_1_5() {
    use wire::pvp::{self, Item};

    let mut service = Service::with_terrain_instances(
        1,
        WorldProfile::builder(),
        terrain_fixture(),
        [8.5, 64.0, 8.5],
    )
    .unwrap();
    service
        .configure_items(gameplay::ItemConfig {
            policy: gameplay::InventoryPolicy::ItemsKeep,
            per_world: 256,
            shared: 1024,
        })
        .unwrap();
    service.configure_crafting(true).unwrap();
    service.enable_control().unwrap();
    let world_handle = service.default_world().unwrap();
    let service = Arc::new(service);
    let server = Server::serve_service(service.clone(), 1, false).await;

    let a = Client::stationary(server.address).await;
    // A plain player gets the vanilla level-0 tree; `/op` level 4 resends
    // EntityEvent 28 and the OWNERS tree (`PlayerList.op`).
    a.wait(|o| o.permission == Some(0) && o.commands.iter().any(|c| c == "help"))
        .await;
    assert!(!a.observe().commands.iter().any(|c| c == "time"));
    op_all(&server.service, &[&a]).await;
    a.wait(|o| o.commands.iter().any(|c| c == "time") && o.commands.iter().any(|c| c == "bossbar"))
        .await;

    // 1. /time set midnight + /time add 100
    a.send(send_command("time set midnight")).await;
    a.wait(|o| o.day_time.is_some_and(|t| (t % 24000) >= 18000))
        .await;
    a.send(send_command("time add 100")).await;
    a.wait(|o| o.day_time.is_some_and(|t| (t % 24000) >= 18100))
        .await;

    // 2. /gamemode creative -> fly ability flags, then back to survival
    a.send(send_command("gamemode creative")).await;
    a.wait(|o| o.gamemode == Some(1) && o.abilities_flags.is_some_and(|f| (f & 0x05) == 0x05))
        .await;
    a.send(vec![0x28, 2]).await;
    // Creative inventory initializes more slots in one tick than the combat burst budget.
    for slot in 36_i16..44 {
        let mut creative_slot = login::Encoder::new(0x39);
        creative_slot.raw(&slot.to_be_bytes());
        creative_slot.varint(0);
        a.send(creative_slot.finish()).await;
    }
    let mut creative_slot = login::Encoder::new(0x39);
    creative_slot.raw(&44_i16.to_be_bytes());
    creative_slot.varint(1);
    creative_slot.varint(Item::IronPickaxe.id());
    creative_slot.varint(1);
    creative_slot.varint(0);
    creative_slot.varint(wire::items::DAMAGE_COMPONENT);
    creative_slot.varint(1);
    creative_slot.varint(7);
    a.send(creative_slot.finish()).await;
    a.wait(|o| o.stacks[44] == Item::new(Item::IronPickaxe.id(), 1, 7).unwrap())
        .await;
    a.send(vec![0x28, 0]).await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    a.send(send_command("gamemode survival")).await;
    a.wait(|o| o.gamemode == Some(0) && o.abilities_flags == Some(0))
        .await;

    // 3. /give diamond 3 -> inventory stack updated
    tokio::time::sleep(Duration::from_millis(1100)).await;
    a.send(send_command("give @s diamond 3")).await;
    let diamond_id = Item::named("minecraft:diamond", 1).unwrap().id();
    a.wait(|o| {
        o.stacks
            .iter()
            .any(|s| s.id() == diamond_id && s.count() >= 3)
    })
    .await;

    // 4. /tp combines absolute, relative and unchanged axes.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    a.send(send_command("tp ~1.5 66 ~")).await;
    a.wait(|o| o.position == [10.0, 66.0, 8.5]).await;

    // 5. /effect give speed 10 1 -> update_mob_effect
    tokio::time::sleep(Duration::from_millis(1100)).await;
    a.send(send_command("effect give @s speed 10 1")).await;
    a.wait(|o| o.mob_effects.get(&0).is_some_and(|&(amp, _)| amp == 1))
        .await;

    // 6. /summon cow -> spawns simulated cow
    tokio::time::sleep(Duration::from_millis(1100)).await;
    a.send(send_command("summon cow ~ ~-2 ~")).await;
    a.wait(|o| o.sim_entities.values().any(|&k| k == pvp::ENTITY_COW))
        .await;

    // 7. /title, /title actionbar, /world info
    tokio::time::sleep(Duration::from_millis(1100)).await;
    a.send(send_command("title @s title \"Hello\"")).await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    a.send(send_command("title @s subtitle \"Sub\"")).await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    a.send(send_command("title @s actionbar \"Alert!\"")).await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    a.send(send_command("world info")).await;
    a.wait(|o| {
        o.titles.iter().any(|t| t == "Hello")
            && o.subtitles.iter().any(|s| s == "Sub")
            && o.actionbars.iter().any(|b| b == "Alert!")
            && o.system_messages.iter().any(|m| m.contains("World "))
    })
    .await;

    // 8. /scoreboard & /bossbar
    tokio::time::sleep(Duration::from_millis(1100)).await;
    for cmd in [
        "scoreboard objectives add Arena dummy",
        "scoreboard objectives setdisplay sidebar Arena",
        "scoreboard players set Kills Arena 100",
        "bossbar add bar1 \"Dragon\"",
        "bossbar set bar1 value 75",
        "bossbar set bar1 players @a",
    ] {
        tokio::time::sleep(Duration::from_millis(1100)).await;
        a.send(send_command(cmd)).await;
    }
    a.wait(|o| {
        o.scoreboard_title.as_deref() == Some("Arena")
            && o.scoreboard_scores.contains(&("Kills".to_owned(), 100))
            && o.bossbars.iter().any(|&(_, act)| act == 0)
    })
    .await;

    // 9. A mid-game joiner receives the sidebar automatically; a vanilla
    // custom boss bar shows only to its player set, so `players @a` adds it.
    let b = Client::stationary(server.address).await;
    b.wait(|o| o.scoreboard_title.as_deref() == Some("Arena"))
        .await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    a.send(send_command("bossbar set bar1 players @a")).await;
    b.wait(|o| {
        o.scoreboard_title.as_deref() == Some("Arena")
            && o.scoreboard_scores.contains(&("Kills".to_owned(), 100))
            && o.bossbars.iter().any(|&(_, act)| act == 0)
    })
    .await;

    // 10. Service direct schema 1.5 control ops + /clear + /kill
    let players = server.service.list_players();
    let alice = players
        .iter()
        .find(|p| p.entity == a.observe().self_entity)
        .unwrap()
        .clone();
    server
        .service
        .send_title(
            alice.entity,
            alice.uuid,
            "SDK".into(),
            "Bridge".into(),
            2,
            10,
            2,
        )
        .await
        .unwrap();
    server
        .service
        .send_actionbar(alice.entity, alice.uuid, "Hotbar".into())
        .await
        .unwrap();
    server
        .service
        .set_scoreboard(world_handle, "BridgeSB".into(), vec![("P1".into(), 7)])
        .await
        .unwrap();
    server
        .service
        .set_bossbar(
            world_handle,
            "sdkbar".into(),
            "SDK Boss".into(),
            0.5,
            1,
            0,
            false,
        )
        .await
        .unwrap();
    server
        .service
        .set_world_time(world_handle, 1000, false)
        .await
        .unwrap();
    let mob_id = server
        .service
        .spawn_mob(world_handle, "pig", [9.0, 64.0, 9.0])
        .await
        .unwrap();
    assert!(mob_id > 0);
    server
        .service
        .give_effect(alice.entity, alice.uuid, "strength", 0, 100)
        .await
        .unwrap();
    server
        .service
        .set_game_mode(alice.entity, alice.uuid, 2)
        .await
        .unwrap();
    a.wait(|o| {
        o.titles.iter().any(|t| t == "SDK")
            && o.actionbars.iter().any(|t| t == "Hotbar")
            && o.scoreboard_title.as_deref() == Some("BridgeSB")
            && o.scoreboard_scores.contains(&("P1".to_owned(), 7))
            && o.sim_entities.get(&mob_id) == Some(&pvp::ENTITY_PIG)
            && o.mob_effects.contains_key(&pvp::EFFECT_STRENGTH)
            && o.gamemode == Some(2)
    })
    .await;

    tokio::time::sleep(Duration::from_millis(1100)).await;
    a.send(send_command("gamemode survival")).await;
    a.wait(|o| o.gamemode == Some(0)).await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    a.send(send_command("clear")).await;
    a.wait(|o| o.stacks.iter().all(|s| *s == Item::Empty)).await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    a.send(send_command("kill")).await;
    a.wait(|o| o.deaths >= 1).await;
    a.send(vec![0x0c, 1]).await;
    a.send(vec![0x0c, 2]).await;
    a.send(vec![0x0c, 0]).await;
    a.wait(|o| {
        o.respawns == 1
            && o.health == Some(20.0)
            && o.scoreboard_title.as_deref() == Some("BridgeSB")
            && o.scoreboard_scores.contains(&("P1".to_owned(), 7))
    })
    .await;

    assert!(!b.stop().await.server_closed);
    assert!(!a.stop().await.server_closed);
    let (_, n) = server.stop().await;
    assert_eq!(n.protocol_errors, 0);
}

#[tokio::test]
async fn v7_persistence_bed_respawn_and_builtin_world_generators() {
    use crate::gameplay::{InventoryPolicy, ItemConfig};
    use crate::world_save::WorldSave;

    // 1. Check built-in Flat and Void generators.
    for (preset, expected_ground) in [
        (smolmc_world::BuiltinPreset::Flat, Material::GrassBlock),
        (smolmc_world::BuiltinPreset::Void, Material::OakPlanks),
    ] {
        let svc = Service::generate_instances(1, WorldProfile::builder(), preset, None).unwrap();
        let w = svc.default_world().unwrap();
        let blocks = svc.read_blocks(w, &[[0, 63, 0], [0, 64, 0]]).unwrap();
        assert_eq!(blocks[0], expected_ground);
        assert_eq!(blocks[1], Material::Air);
        svc.shutdown().await.unwrap();
    }

    // 2. Islands generator + SMOLWS07 persistence across full restart.
    let save_dir = std::env::temp_dir().join(format!(
        "smc-v7-{}-{}",
        std::process::id(),
        Instant::now().elapsed().as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&save_dir);

    let new_islands = |save: &std::path::Path| {
        let mut service = Service::generate_instances(
            1,
            WorldProfile::builder(),
            smolmc_world::BuiltinPreset::Islands,
            None,
        )
        .unwrap();
        service
            .configure_items(ItemConfig {
                policy: InventoryPolicy::ItemsKeep,
                per_world: 256,
                shared: 1024,
            })
            .unwrap();
        service.configure_crafting(true).unwrap();
        let (store, _) = WorldSave::open_with_source(&mut service, None, save, None, None).unwrap();
        (Arc::new(service), Arc::new(store))
    };

    {
        let (service, store) = new_islands(&save_dir);
        let server = Server::serve_service(Arc::clone(&service), 1, false).await;
        let a = Client::stationary(server.address).await;
        a.wait(|o| o.recipe_count == Some(73) && o.food == Some(20))
            .await;

        // Right-click the island white bed at [-2, 64, 3] during daytime first, then set midnight.
        a.send(item_place_face([-2, 64, 3], 1, 1)).await;
        a.wait(|o| {
            o.system_messages
                .iter()
                .any(|m| m == "block.minecraft.set_spawn")
        })
        .await;

        op_all(&server.service, &[&a]).await;
        a.send(send_command("time set midnight")).await;
        a.wait(|o| o.day_time.is_some_and(|t| (t % 24000) >= 18000))
            .await;

        a.send(send_command("effect give @s speed 60 0")).await;
        a.wait(|o| o.mob_effects.contains_key(&0)).await;

        // Drop 7 blocks (71 -> 64) for 4.0 fall damage (health = 16.0 < 20.0).
        a.send(move_pos_on_ground([0.5, 71.0, 0.5], false)).await;
        tokio::time::sleep(Duration::from_millis(60)).await;
        a.send(move_pos_on_ground([0.5, 64.0, 0.5], true)).await;
        a.wait(|o| o.health.is_some_and(|h| h <= 16.0)).await;

        assert!(!a.stop().await.server_closed);
        tokio::time::sleep(Duration::from_millis(80)).await;
        let receipt = store.checkpoint(&server.service).await.unwrap();
        assert!(receipt.bytes > 0);
        let raw = std::fs::read(save_dir.join("world.smol")).unwrap();
        assert!(raw.starts_with(b"SMOLWS07"));
        drop(store);
        let (_, n) = server.stop().await;
        assert_eq!(n.protocol_errors, 0);
    }

    // 3. Restart from SMOLWS07, verify clock/health/effect/bed respawn + missing-bed fallback.
    {
        let (service, store) = new_islands(&save_dir);
        let world_handle = service.default_world().unwrap();
        let server = Server::serve_service(Arc::clone(&service), 1, false).await;
        let a = Client::stationary(server.address).await;
        a.wait(|o| {
            o.day_time.is_some_and(|t| (t % 24000) >= 18000)
                && o.health.is_some_and(|h| h < 20.0)
                && o.mob_effects.contains_key(&0)
        })
        .await;

        // Kill and respawn -> should land at the bed stand-up position [-2.5, 64.0, 3.5].
        op_all(&server.service, &[&a]).await;
        a.send(send_command("kill")).await;
        a.wait(|o| o.deaths >= 1).await;
        a.send(vec![0x0c, 0]).await;
        a.wait(|o| {
            o.respawns >= 1
                && (o.position[0] - (-2.5)).abs() < 0.2
                && (o.position[1] - 64.0).abs() < 0.2
                && (o.position[2] - 3.5).abs() < 0.2
        })
        .await;

        // Break the bed in world overlay while alive, then die & respawn -> fallback to world spawn + GameEvent(0, 0.0).
        server
            .service
            .edit_terrain(
                world_handle,
                vec![([-2, 64, 3], Material::Air), ([-2, 64, 4], Material::Air)],
            )
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(1100)).await;
        a.send(send_command("kill")).await;
        a.wait(|o| o.deaths >= 2).await;
        a.send(vec![0x0c, 0]).await;
        a.wait(|o| {
            o.respawns >= 2
                && (o.position[0] - 0.5).abs() < 0.2
                && (o.position[1] - 64.0).abs() < 0.2
                && (o.position[2] - 0.5).abs() < 0.2
                && o.game_events.contains(&(0, 0.0))
        })
        .await;

        assert!(!a.stop().await.server_closed);
        drop(store);
        let (_, n) = server.stop().await;
        assert_eq!(n.protocol_errors, 0);
    }

    let _ = std::fs::remove_dir_all(&save_dir);
}
