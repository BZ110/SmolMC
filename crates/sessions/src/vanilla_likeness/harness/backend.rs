//! Reusable dual-backend test runner (`Awaiting validation`).
//!
//! Wraps both the in-process SmolMC [`Server`] (virtual clock) and the live
//! unmodified vanilla 26.3 [`Stock`] dedicated server (`tick freeze` / `tick step`)
//! behind one uniform async API so a single scenario function can execute the
//! **exact same behavioral assertions** against both servers.
//!
//! Expectations are authored solely from `unz/` and embedded inside the scenario
//! body — never derived from either backend's output. A failure on `Stock`
//! indicates an expectation or harness bug; a failure on `SmolMc` indicates a
//! SmolMC parity gap or discrepancy.

use super::packets::{Cb, out};
use super::stock::{Stock, StockOptions};
use super::{AutoReply, Client, Server, Spec};
use crate::vanilla_likeness::vanilla;

pub enum Backend {
    SmolMc(Server),
    Stock(Stock),
}

impl Backend {
    /// Starts an in-process SmolMC server (must be called from
    /// `#[tokio::test(start_paused = true)]`).
    pub async fn smolmc(spec: Spec) -> Self {
        let s = Server::start(spec).await;
        s.service.enable_control().expect("enable_control");
        Self::SmolMc(s)
    }

    /// Starts an isolated unmodified vanilla 26.3 dedicated server (`profile`
    /// is `"smolmc-flat"` or `"vanilla-flat"`), already frozen after initial
    /// world setup once `freeze()` is called (or use [`Self::stock_frozen`]).
    pub async fn stock(profile: &str) -> Self {
        Self::Stock(Stock::start(profile).await)
    }

    /// [`Self::stock`] with [`StockOptions`] (operator levels, server
    /// properties, management server; see `stock.rs`).
    pub async fn stock_with(profile: &str, options: StockOptions) -> Self {
        Self::Stock(Stock::start_with(profile, options).await)
    }

    pub fn is_stock(&self) -> bool {
        matches!(self, Self::Stock(_))
    }

    /// Connects a client through the backend's join sequence.
    pub async fn join(&self, name: &str) -> Client {
        match self {
            Self::SmolMc(s) => s.join(name).await,
            Self::Stock(s) => s.join(name).await,
        }
    }

    /// Joins with explicit automatic replies (e.g. `player_loaded: false`):
    /// [`Server::join_with`] / [`Stock::join_with`].
    pub async fn join_with(&self, name: &str, auto: AutoReply) -> Client {
        match self {
            Self::SmolMc(s) => s.join_with(name, auto).await,
            Self::Stock(s) => s.join_with(name, auto).await,
        }
    }

    /// Freezes the stock server (`tick freeze`) so subsequent `tick(n)` calls
    /// step deterministically; no-op on SmolMC (virtual clock is already paused).
    pub async fn freeze(&self) {
        if let Self::Stock(s) = self {
            s.freeze().await;
        }
    }

    /// Advances `n` ticks one tick at a time (per-tick event timestamps).
    pub async fn tick(&self, n: u64) {
        match self {
            Self::SmolMc(s) => s.tick(n).await,
            Self::Stock(s) => s.step(n).await,
        }
    }

    /// Advances `n` ticks in bulk when exact per-tick timestamps during the
    /// fast-forward are not needed (single `tick step N` on Stock).
    pub async fn tick_bulk(&self, n: u64) {
        match self {
            Self::SmolMc(s) => s.tick(n).await,
            Self::Stock(s) => s.step_bulk(n).await,
        }
    }

    /// Waits for clientbound traffic to settle without advancing ticks.
    pub async fn quiet(&self) {
        match self {
            Self::SmolMc(s) => s.settle().await,
            Self::Stock(s) => s.quiet().await,
        }
    }

    /// Places a block fixture (`block` without `minecraft:`, optional state
    /// properties `[("facing", "west"), ...]`).
    pub async fn set_block(&self, pos: [i32; 3], block: &str, props: &[(&str, &str)]) {
        match self {
            Self::SmolMc(s) => s.fixture_block(pos, block, props).await,
            Self::Stock(s) => {
                let spec = if props.is_empty() {
                    format!("minecraft:{block}")
                } else {
                    let kv: Vec<String> = props.iter().map(|(k, v)| format!("{k}={v}")).collect();
                    format!("minecraft:{block}[{}]", kv.join(","))
                };
                s.setblock(pos, &spec).await;
            }
        }
    }

    /// Clears a player's inventory and places `item x count` in hotbar slot 0 (menu slot 36).
    pub async fn set_hotbar0(&self, c: &Client, name: &str, item: Option<(&str, i32)>) {
        match self {
            Self::SmolMc(s) => {
                if let Some((it, count)) = item {
                    s.fixture_inventory(c, &[(36, it, count)]).await;
                } else {
                    s.fixture_inventory(c, &[]).await;
                }
            }
            Self::Stock(s) => {
                s.clear(name).await;
                if let Some((it, count)) = item {
                    s.give(name, &format!("minecraft:{it}"), count).await;
                }
                s.step(1).await;
            }
        }
    }

    /// Sets multiple hotbar slots `(0..=8, item, count)` on a clean inventory.
    pub async fn set_hotbar_slots(&self, c: &Client, name: &str, slots: &[(usize, &str, i32)]) {
        match self {
            Self::SmolMc(s) => {
                let mapped: Vec<(usize, &str, i32)> =
                    slots.iter().map(|&(h, it, n)| (36 + h, it, n)).collect();
                s.fixture_inventory(c, &mapped).await;
            }
            Self::Stock(s) => {
                s.clear(name).await;
                for &(h, it, n) in slots {
                    s.run(
                        &format!("item replace entity {name} hotbar.{h} with minecraft:{it} {n}"),
                        "Replaced ",
                    )
                    .await;
                }
                s.step(1).await;
            }
        }
    }

    /// Moves/teleports a player to `pos` (with optional `(yaw, pitch)`).
    pub async fn move_player(
        &self,
        c: &Client,
        name: &str,
        pos: [f64; 3],
        rot: Option<(f32, f32)>,
    ) {
        match self {
            Self::SmolMc(s) => {
                // `/tp` server-side teleport (stock runs `s.tp`): a raw
                // move packet crossing the moved-wrongly limit or moving
                // horizontally in mid-air is rejected by the movement
                // check — as in vanilla — so the authoritative reposition
                // goes through the command. The follow-up move packet then
                // applies the rotation (the teleport confirmation accepts
                // it; `CommandTeleport` keeps the rotation).
                s.grant_operator(c).await;
                s.command_feedback(
                    c,
                    &format!("tp {} {} {}", pos[0], pos[1], pos[2]),
                    "commands.teleport.success",
                    10,
                )
                .await;
                c.st().position = Some(pos);
                if let Some((yaw, pitch)) = rot {
                    c.st().rotation = (yaw, pitch);
                    c.send_all(vec![
                        out::move_pos_rot(pos, yaw, pitch, true),
                        out::client_tick_end(),
                    ]);
                } else {
                    c.send_all(vec![out::move_pos(pos, true), out::client_tick_end()]);
                }
                s.tick(1).await;
            }
            Self::Stock(s) => {
                s.tp(name, pos, rot).await;
                s.step(1).await;
            }
        }
    }

    /// Summons a mob at `pos` and returns its observed entity ID on `observer`.
    pub async fn summon_mob(&self, observer: &Client, kind: &str, pos: [f64; 3]) -> i32 {
        let want_kind = vanilla::entity_type(kind);
        match self {
            Self::SmolMc(s) => {
                // The stock branch summons `{NoAI:1b}`; both backends must
                // run the same scenario (e.g. a burning creeper must not
                // swell and explode under the fire-aspect rows).
                let id = s.fixture_mob_configured(kind, pos, "{NoAI:1b}").await;
                s.tick(1).await;
                id
            }
            Self::Stock(s) => {
                let mark = observer.mark();
                s.summon(&format!("minecraft:{kind}"), pos, Some("{NoAI:1b}"))
                    .await;
                s.step(1).await;
                observer
                    .events_since(mark)
                    .iter()
                    .find_map(|e| match e.pkt {
                        Cb::AddEntity { id, kind: k, .. } if k == want_kind => Some(id),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("stock summon {kind} did not emit AddEntity"))
            }
        }
    }

    /// Sets world time of day.
    pub async fn time_set(&self, ticks: u64) {
        match self {
            Self::SmolMc(s) => s.fixture_time(ticks as i64, false).await,
            Self::Stock(s) => {
                s.time_set(ticks).await;
                s.step(1).await;
            }
        }
    }

    /// Triggers an authoritative player-inventory snapshot via stale `stateId`
    /// (`ServerGamePacketListenerImpl.handleContainerClick`).
    pub async fn refresh_inventory(&self, c: &Client) {
        let stale = c.st().inventory_state.wrapping_add(1);
        c.send(out::container_click(
            0,
            stale,
            -1,
            0,
            out::PICKUP,
            &[],
            None,
        ));
        self.quiet().await;
        self.tick(1).await;
    }

    /// Advances tick-by-tick up to `max` ticks until `pred` holds for `c`.
    pub async fn until(
        &self,
        c: &Client,
        max: u64,
        what: &str,
        pred: impl Fn(&super::ClientState) -> bool,
    ) -> u64 {
        self.quiet().await;
        for t in 0..=max {
            if pred(&c.st()) {
                return t;
            }
            if t < max {
                self.tick(1).await;
            }
        }
        panic!(
            "dual-backend condition `{what}` not reached within {max} ticks (stock={})",
            self.is_stock()
        );
    }
}
