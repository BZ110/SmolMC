//! `/datapack` in a world created with every built-in feature pack:
//! `commands.datapack.disable.failed.feature`. Status: awaiting independent
//! validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/dedicated/DedicatedServerProperties.java` 190:
//!   `initial-enabled-packs` selects the packs of a newly created world.
//!   Feature packs come from `ServerPacksSource.createBuiltinPack` with
//!   `PackSource.FEATURE`; their `pack.mcmeta` (`data/minecraft/datapacks/
//!   {minecart_improvements,redstone_experiments,trade_rebalance}`) request
//!   one feature flag each, so the world's enabled features include them.
//! - `server/commands/DataPackCommand.java` `getPack`: unknown → `unknown`;
//!   enabling a selected pack → `commands.datapack.enable.failed` [id];
//!   disabling an unselected one → `commands.datapack.disable.failed` [id];
//!   disabling a selected pack with non-empty requested features whose
//!   source is FEATURE → `commands.datapack.disable.failed.feature` [id]
//!   (checked before the flag check); all are execution errors.
//!   `listEnabledPacks` → `commands.datapack.list.enabled.success`
//!   [selected count, links]; `listAvailablePacks` lists unselected packs
//!   whose features are enabled, none → `commands.datapack.list.available
//!   .none`.
//!
//! The default-world rows (`disable.failed`, `enable.failed.no_flags`) are
//! `edge_cmds_exec::datapack_function_failures`.
use super::edge_cmds_support::{exec_error, expect_key};
use super::edge_waudit_cmd_support::fargs;
use super::edge_wres_feat_support::*;
use super::edge_wres_support::dual_with;
use crate::vanilla_likeness::harness::backend::Backend;
#[allow(unused_imports)]
use crate::vanilla_likeness::harness::stock::StockOptions;

/// VANILLA: module docs.
/// EXPECT (world packs vanilla + the three feature packs):
///   `/datapack disable <p>` → `commands.datapack.disable.failed.feature`
///   [p] for each of minecart_improvements, redstone_experiments,
///   trade_rebalance; `/datapack enable minecart_improvements` →
///   `commands.datapack.enable.failed` [minecart_improvements];
///   `/datapack list enabled` → `list.enabled.success` with count 4;
///   `/datapack list available` → `list.available.none`.
/// DETECTS: feature packs that can be disabled at runtime, the feature
///   check applied before the "already enabled" check, feature packs not
///   selected at world creation.
async fn feature_packs_cannot_be_disabled(b: &Backend) {
    let c = join_op(b, "PackFeat").await;
    let mut bad = Vec::new();
    for p in [
        "minecart_improvements",
        "redstone_experiments",
        "trade_rebalance",
    ] {
        let t = exec_error(
            b,
            &c,
            &format!("datapack disable {p}"),
            "commands.datapack.disable.failed.feature",
        )
        .await;
        if fargs(&t) != [p] {
            bad.push(format!("disable {p}: args {:?}", fargs(&t)));
        }
    }
    let t = exec_error(
        b,
        &c,
        "datapack enable minecart_improvements",
        "commands.datapack.enable.failed",
    )
    .await;
    if fargs(&t) != ["minecart_improvements"] {
        bad.push(format!("enable: args {:?}", fargs(&t)));
    }
    let t = expect_key(
        b,
        &c,
        "datapack list enabled",
        "commands.datapack.list.enabled.success",
    )
    .await;
    if fargs(&t).first().map(String::as_str) != Some("4") {
        bad.push(format!("list enabled: args {:?}", fargs(&t)));
    }
    expect_key(
        b,
        &c,
        "datapack list available",
        "commands.datapack.list.available.none",
    )
    .await;
    assert!(
        bad.is_empty(),
        "datapack deviations:\n  {}",
        bad.join("\n  ")
    );
    c.assert_healthy();
}

dual_with! {
    edge_wres_feat_pack_feature_packs_cannot_be_disabled => feature_packs_cannot_be_disabled()
        [packs("vanilla,minecart_improvements,redstone_experiments,trade_rebalance")];
}
