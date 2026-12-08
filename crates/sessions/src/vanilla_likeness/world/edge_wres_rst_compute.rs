//! `command.compute.result.named.invalid` with context providers from a
//! data pack that is present when the server starts. Status: awaiting
//! independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/commands/ComputeCommand.java`: `computeAsInt` catches the
//!   `ArithmeticException` of `getIntUnsafe`, `computeAsFloat` the one of
//!   `getFloatUnsafe` and non-finite results (`Float.toString`), and
//!   `throwInvalidValue` uses `INVALID_NAMED_VALUE`
//!   (`command.compute.result.named.invalid` [`translationArg(id)`, value])
//!   when the provider holder has a key, i.e. it was referenced by id from
//!   the `context_int_provider` / `context_float_provider` registries
//!   (`ResourceOrIdArgument` tries an identifier first). Successful named
//!   integers reply `command.compute.result.named.exact` [id, result].
//! - `resources/RegistryDataLoader.java` `RELOADABLE_REGISTRIES` lists
//!   `CONTEXT_INT_PROVIDER` / `CONTEXT_FLOAT_PROVIDER`; their entries come
//!   from `data/<ns>/context_int_provider/<path>.json` etc. of the selected
//!   packs.
//! - `server/commands/DataPackCommand.java` `createPack` writes
//!   `<world>/datapacks/<id>/pack.mcmeta` and `data/` without selecting
//!   the pack; on the next start `MinecraftServer.configurePackRepository`
//!   selects every available pack that is neither selected nor disabled
//!   ("Found new data pack ..., loading it automatically").
//! - Division by zero: `.../providers/number/ints/Quotient` (Java int
//!   division → "/ by zero"); the float quotient yields Infinity / NaN.
use super::edge_cmds_support::expect_key;
use super::edge_waudit_fn_support::{finish, row};
use super::edge_wres_rst_support::*;
use crate::vanilla_likeness::harness::backend::Backend;

const P: &str = "WresCompute";
const PACK: &str = "wres";

/// Writes `data/<rel>` files into the created pack of the stock world
/// (fixture; SmolMC has no data packs: MISSING FUNCTIONALITY).
fn write_pack(b: &Backend, files: &[(&str, &str)]) {
    let stock = super::edge_wres_support::stock_only(b, "world datapacks directory");
    let data = stock
        .work_dir()
        .join("world/datapacks")
        .join(PACK)
        .join("data");
    assert!(
        data.is_dir(),
        "PRECONDITION: `datapack create {PACK}` made {}",
        data.display()
    );
    for (rel, body) in files {
        let p = data.join(rel);
        std::fs::create_dir_all(p.parent().unwrap())
            .unwrap_or_else(|e| panic!("ENV: mkdir {}: {e}", p.display()));
        std::fs::write(&p, body).unwrap_or_else(|e| panic!("ENV: write {}: {e}", p.display()));
    }
}

/// VANILLA: module docs.
/// PATH: `datapack create wres` → provider files written → restart (the
///   pack is selected at start) → `/compute` by id.
/// EXPECT:
///   - `compute default integer wres:five` → `named.exact` [wres:five, 5]
///     (the pack's registry entries are loaded);
///   - `compute default integer wres:div_zero` → failure `named.invalid`
///     [wres:div_zero, "/ by zero"];
///   - `compute default float wres:inf` → failure `named.invalid`
///     [wres:inf, "Infinity"];
///   - `compute default float wres:nan` → failure `named.invalid`
///     [wres:nan, "NaN"].
/// DETECTS: a missing named-invalid branch (unnamed key or no id), the id
///   rendered wrongly, packs not loaded from the world at start.
async fn named_invalid(r: &mut Rr) {
    let c = r.join(P).await;
    {
        let b = r.b();
        op(b, &c).await;
        expect_key(
            b,
            &c,
            &format!("datapack create {PACK} \"Wres\""),
            "commands.datapack.create.success",
        )
        .await;
        write_pack(
            b,
            &[
                (
                    "wres/context_int_provider/five.json",
                    r#"{"type":"minecraft:constant","value":5}"#,
                ),
                (
                    "wres/context_int_provider/div_zero.json",
                    r#"{"type":"minecraft:div","left":1,"right":0}"#,
                ),
                (
                    "wres/context_float_provider/inf.json",
                    r#"{"type":"minecraft:div","left":1,"right":0}"#,
                ),
                (
                    "wres/context_float_provider/nan.json",
                    r#"{"type":"minecraft:div","left":0,"right":0}"#,
                ),
            ],
        );
    }
    let c = r.restart(vec![c], &[P]).await.remove(0);
    let b = r.b();
    op(b, &c).await;
    let k = "command.compute.result.";
    let mut bad = Vec::new();
    for (cmd, err, key, args) in [
        (
            "compute default integer wres:five",
            false,
            "named.exact",
            ["wres:five", "5"],
        ),
        (
            "compute default integer wres:div_zero",
            true,
            "named.invalid",
            ["wres:div_zero", "/ by zero"],
        ),
        (
            "compute default float wres:inf",
            true,
            "named.invalid",
            ["wres:inf", "Infinity"],
        ),
        (
            "compute default float wres:nan",
            true,
            "named.invalid",
            ["wres:nan", "NaN"],
        ),
    ] {
        row(
            b,
            &c,
            &mut bad,
            cmd,
            err,
            &format!("{k}{key}"),
            Some(&args[..]),
        )
        .await;
    }
    finish("compute with a pack loaded at start", &bad);
    c.assert_healthy();
}

dual_rst! {
    compute_named_invalid_with_pack_loaded_at_start => named_invalid;
}
