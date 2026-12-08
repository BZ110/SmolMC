//! Shared support for the `world::edge_wres_*` slice (World residual pass:
//! the audit's NEEDS HARNESS rows and its "not authored (coverable)" rows).
//! Status: awaiting independent validation.
//!
//! Nothing here computes an expected value. Expectations live in the
//! scenario modules and come from `unz/net/minecraft/**` only.
//!
//! # Dual scenarios with stock options
//!
//! [`dual_with!`] generates, for every scenario, one SmolMC
//! `#[tokio::test(start_paused = true)]` and one ignored stock witness
//! `stock::<name>` started with [`StockOptions`] (`Stock::start_with`:
//! `ops.json` levels, `server.properties` keys, the management server).
//!
//! SmolMC has no `server.properties`, `ops.json`, permission levels or
//! management server. A scenario whose precondition is one of those cannot
//! be set up there, so the SmolMC test calls [`smolmc_options`] first, which
//! panics with `MISSING FUNCTIONALITY` naming every option it cannot apply
//! (a valid fixture failure, see `AUTHORING.md` 4). The full vanilla
//! assertions follow, so the test becomes meaningful once SmolMC can
//! represent the option. A scenario with `StockOptions::default()` runs
//! unchanged on SmolMC.
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::stock::{Stock, StockOptions};

/// Panics with `MISSING FUNCTIONALITY` if `opts` asks for anything the
/// SmolMC harness cannot configure (any `server.properties` entry, any
/// `ops.json` level, the management server). Default options pass.
pub(super) fn smolmc_options(opts: &StockOptions) {
    let mut missing = Vec::new();
    for (k, v) in &opts.properties {
        missing.push(format!("server.properties `{k}={v}`"));
    }
    for (name, level) in &opts.ops {
        missing.push(format!(
            "ops.json entry {name} at permission level {level} (PlayerList.op / ServerOpListEntry)"
        ));
    }
    if opts.management {
        missing.push("JSON-RPC management server (server/jsonrpc)".into());
    }
    if !missing.is_empty() {
        panic!(
            "MISSING FUNCTIONALITY: the SmolMC harness cannot configure {}",
            missing.join(", ")
        );
    }
}

/// The stock server behind `b`, or a `MISSING FUNCTIONALITY` panic naming
/// `what` (a stock-only control such as a same-world restart or a
/// management-server call) on SmolMC.
pub(super) fn stock_only<'a>(b: &'a Backend, what: &str) -> &'a Stock {
    match b {
        Backend::Stock(s) => s,
        Backend::SmolMc(_) => panic!("MISSING FUNCTIONALITY: the SmolMC harness has no {what}"),
    }
}

/// Dual-backend pairs with stock options.
///
/// ```ignore
/// dual_with! {
///     /// doc block
///     name => scenario(arg1, arg2) [StockOptions::default().op("P", 2)];
///     other => scenario2() [StockOptions::default()] in "vanilla-flat";
/// }
/// ```
///
/// `$name` runs on SmolMC (`Spec::survival()`, control enabled, after
/// [`smolmc_options`]); `stock::$name` (ignored) runs the identical
/// scenario on stock vanilla 26.3 started with the options (profile
/// `smolmc-flat` unless `in "<profile>"` is given). Each scenario is
/// `async fn(&Backend, args..)`; it calls `b.freeze()` itself if needed.
macro_rules! dual_with {
    ($($(#[$m:meta])* $name:ident => $scenario:ident ( $($arg:expr),* ) [ $opts:expr ] $(in $profile:literal)?;)*) => {
        $(
            $(#[$m])*
            #[tokio::test(start_paused = true)]
            async fn $name() {
                let b = crate::vanilla_likeness::harness::backend::Backend::smolmc(
                    crate::vanilla_likeness::harness::Spec::survival(),
                )
                .await;
                super::edge_wres_support::smolmc_options(&$opts);
                $scenario(&b $(, $arg)*).await;
            }
        )*
        mod stock {
            #[allow(unused_imports)]
            use super::*;
            $(
                #[tokio::test]
                #[ignore = "requires stock vanilla 26.3"]
                async fn $name() {
                    #[allow(unused_mut, unused_assignments)]
                    let mut profile = "smolmc-flat";
                    $(profile = $profile;)?
                    let b = crate::vanilla_likeness::harness::backend::Backend::stock_with(
                        profile,
                        $opts,
                    )
                    .await;
                    super::$scenario(&b $(, $arg)*).await;
                }
            )*
        }
    };
}
pub(super) use dual_with;

#[test]
fn edge_wres_support_self_check() {
    smolmc_options(&StockOptions::default());
    let r = std::panic::catch_unwind(|| {
        smolmc_options(
            &StockOptions::default()
                .op("P", 2)
                .property("spawn-protection", "4"),
        )
    });
    let msg = r
        .err()
        .and_then(|e| e.downcast_ref::<String>().cloned())
        .expect("non-default options must panic");
    assert!(msg.starts_with("MISSING FUNCTIONALITY"), "{msg}");
    assert!(
        msg.contains("spawn-protection=4") && msg.contains("level 2"),
        "{msg}"
    );
}
