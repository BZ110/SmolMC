//! Restart rig for the `world::edge_wres_rst_*` scenarios (level and player
//! data across a same-world server restart). Status: awaiting independent
//! validation.
//!
//! Nothing here computes an expected value; the scenario modules derive
//! every expectation from `unz/net/minecraft/**`.
//!
//! # Restart on the two backends
//!
//! - Stock: [`Stock::restart`] sends `stop` (`MinecraftServer.stopServer`:
//!   `PlayerList.saveAll`, `saveAllChunks`, level data and saved data such
//!   as `WeatherData`, `WorldBorder`, the clock states, game rules), then
//!   starts a new server process on the SAME work directory (same world,
//!   same `ops.json`). Clients connected before are dropped first. The new
//!   process starts unfrozen; [`Rr::restart`] freezes it again before any
//!   player joins, so only the ticks between "Done" and `tick freeze` run.
//! - SmolMC: as `edge_dims_support::Rig::rejoin`: checkpoint the world save
//!   while the players are online, shut the server down, start a new one
//!   on the same save directory (`Server::start_with_save`) and join the
//!   same names in the same order (same harness UUIDs).
//!
//! Operator status: on stock the first grant is a console `op` (written to
//! `ops.json`, which a restart keeps), so after a restart the player joins
//! as an operator (`PlayerList.placeNewPlayer` →
//! `sendPlayerPermissionLevel`, EntityEvent 28 + Commands). SmolMC has no
//! operator list: `Server::grant_operator` panics with MISSING FUNCTIONALITY.
use super::edge_dims_support::SaveDir;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::stock::StockOptions;
use crate::vanilla_likeness::harness::{
    Client, ClientState, Event, Server, Spec, fmt_events, operator_gate_reached,
};
use std::sync::Arc;

/// A backend that can be restarted on the same world.
pub(super) struct Rr {
    b: Option<Backend>,
    save: Option<(Arc<crate::world_save::WorldSave>, SaveDir)>,
}

impl Rr {
    /// SmolMC with a world save; control enabled before the first join.
    pub async fn smolmc(tag: &str) -> Self {
        let dir = SaveDir::new(&format!("wres_rst_{tag}"));
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        s.service.enable_control().expect("enable_control");
        Self {
            b: Some(Backend::SmolMc(s)),
            save: Some((save, dir)),
        }
    }

    /// A fresh stock server (`smolmc-flat`), frozen.
    pub async fn stock() -> Self {
        let b = Backend::stock_with("smolmc-flat", StockOptions::default()).await;
        b.freeze().await;
        Self {
            b: Some(b),
            save: None,
        }
    }

    pub fn b(&self) -> &Backend {
        self.b.as_ref().expect("backend")
    }

    /// Joins `name` and waits until it has sent `ServerboundPlayerLoaded`
    /// (the harness sends it after the first chunk batch).
    pub async fn join(&self, name: &str) -> Client {
        let c = self.b().join(name).await;
        wait(
            self.b(),
            &c,
            200,
            "client loaded (first chunk batch)",
            |st| st.loaded_sent,
        )
        .await;
        c
    }

    /// Restarts the server on the same world (see the module docs) and
    /// joins `names` again in order. `clients` are dropped first.
    pub async fn restart(&mut self, clients: Vec<Client>, names: &[&str]) -> Vec<Client> {
        match self.b.as_mut().expect("backend") {
            Backend::Stock(s) => {
                drop(clients);
                s.restart().await;
                s.freeze().await;
            }
            Backend::SmolMc(_) => {
                let Some(Backend::SmolMc(s)) = self.b.take() else {
                    unreachable!()
                };
                let (save, dir) = self.save.take().expect("SmolMC save");
                save.checkpoint(&s.service)
                    .await
                    .expect("PRECONDITION: SmolMC world save checkpoint");
                drop(clients);
                s.shutdown().await;
                drop(save);
                let (s2, save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
                s2.service.enable_control().expect("enable_control");
                self.save = Some((save2, dir));
                self.b = Some(Backend::SmolMc(s2));
            }
        }
        let mut out = Vec::new();
        for name in names {
            out.push(self.join(name).await);
        }
        out
    }
}

/// Waits (bounded) until `pred(client state)` holds (`pred` must not call
/// any other client accessor: the state lock is held while it runs):
/// SmolMC up to `max` virtual ticks; stock up to `max` quiet periods (the
/// level stays frozen; players and the network run in real time).
pub(super) async fn wait(
    b: &Backend,
    c: &Client,
    max: u64,
    what: &str,
    pred: impl Fn(&ClientState) -> bool,
) {
    for _ in 0..=max {
        let ok = pred(&c.st());
        if ok {
            return;
        }
        match b {
            Backend::SmolMc(s) => s.tick(1).await,
            Backend::Stock(s) => s.quiet().await,
        }
    }
    let ev = c.events_since(0);
    panic!(
        "`{what}` not reached within {max} ticks/quiet periods; last events:\n{}",
        fmt_events(&ev[ev.len().saturating_sub(25)..])
    );
}

/// Grants operator status: SmolMC `grant_operator` (MISSING FUNCTIONALITY
/// until an operator list exists); stock console `op` unless the player
/// already joined as an operator (after a restart, from `ops.json`), then
/// waits for the own EntityEvent 28 followed by Commands.
pub(super) async fn op(b: &Backend, c: &Client) {
    match b {
        Backend::SmolMc(s) => s.grant_operator(c).await,
        Backend::Stock(s) => {
            let entity = c.entity();
            if !operator_gate_reached(&c.events_since(0), entity) {
                let name = c.st().name.clone();
                s.op(&name).await;
            }
            wait(b, c, 40, "operator gate (EntityEvent 28, Commands)", |st| {
                operator_gate_reached(&st.events, entity)
            })
            .await;
        }
    }
}

/// Lets player ticks pass without level ticks: SmolMC `n` virtual ticks,
/// stock `n` quiet periods (>= 150 ms each, players tick at 20/s).
pub(super) async fn player_ticks(b: &Backend, n: u64) {
    for _ in 0..n {
        match b {
            Backend::SmolMc(s) => s.tick(1).await,
            Backend::Stock(s) => s.quiet().await,
        }
    }
}

/// Every `ClientboundSetHealthPacket` (health, food, saturation) in `ev`.
pub(super) fn healths(ev: &[Event]) -> Vec<(f32, i32, f32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::Health {
                health,
                food,
                saturation,
            } => Some((health, food, saturation)),
            _ => None,
        })
        .collect()
}

/// Dual restart scenarios: `$name` on SmolMC (world save + restart),
/// `stock::$name` (ignored) on stock vanilla 26.3 with `Stock::restart`.
/// Each scenario is `async fn(&mut Rr)`.
macro_rules! dual_rst {
    ($($(#[$m:meta])* $name:ident => $scenario:ident;)*) => {
        $(
            $(#[$m])*
            #[tokio::test(start_paused = true)]
            async fn $name() {
                let mut r = super::edge_wres_rst_support::Rr::smolmc(stringify!($name)).await;
                $scenario(&mut r).await;
            }
        )*
        mod stock {
            #[allow(unused_imports)]
            use super::*;
            $(
                #[tokio::test]
                #[ignore = "requires stock vanilla 26.3"]
                async fn $name() {
                    let mut r = super::super::edge_wres_rst_support::Rr::stock().await;
                    super::$scenario(&mut r).await;
                }
            )*
        }
    };
}
pub(super) use dual_rst;
