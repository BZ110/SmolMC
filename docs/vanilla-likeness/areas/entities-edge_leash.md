# Area Validation: `entities::edge_leash_*` (+ `harness/packets.rs` Phase-2 Codecs)

- **Status:** Validated across Gates 1–4; ready for integration commit.
- **Scope:** Full 26.3 `Leashable` / `LeadItem` / `LeashFenceKnotEntity` / `Entity` leash interaction surface beyond the existing basic player-pig `lead_attach_and_release_send_entity_link`, conversion S7, and knot-restore `edge_waudit_trk_link` tests, plus shared `harness/packets.rs` Phase-2 codec extensions (`SuspiciousStewEffects`, `Instrument` / `InstrumentRef`, `MetaValue::{Vec3f, Quat}`, `SNIFFER_STATE | ARMADILLO_STATE | DYE_COLOR`, `Cb::MountScreenOpen`).

## Gate Results

1. **Gate-1 (`vl-validator` automated non-author review — NOT independent human review):**
   - Rounds 1 & 2 caught real test bugs (`>5.5` block-reach drop, `("lead", 1)` leaving empty hand, `5`-tick fence-break check, equidistant `pig1`/`pig2` selector tie) and tightened far-fence same-tick temp-knot disposal check.
   - **Round-3 Verdict:** **`ACCEPT`** (blocking findings EMPTY; 0 residuals).
2. **Gate-2 (Offline codecs + Live SmolMC):**
   - `vanilla_likeness::harness::packets::tests`: **4/4 PASS**.
   - `vanilla_likeness::entities::edge_leash_`: **2 passed** (`edge_leash_support::tests`), **9 failed** (live SmolMC missing lead/knot/camel/oak_boat/armor_stand/sulfur_cube handling, `rc=101`, `0` decode errors), **9 ignored** (`_stock`).
3. **Gate-3 (Live unmodified Stock 26.3 witnesses):**
   - `edge_leash_matrix::` (2/2 PASS) + `edge_leash_physics::` (4/4 PASS) + `edge_leash_knots::` (3/3 PASS) = **9/9 PASS** (`0` failed).
4. **Gate-4 (Throwaway mutations in `${VL_WORK_DIR:-/tmp/vl-work}/mut-leash`, deleted after verification):**
   - Mutation 1 (`packets.rs` `Cb::MountScreenOpen` `entity_id: r.i32()?` -> `r.varint()?`): target `cb_mount_screen_open_roundtrip` failed specifically (`rc=101`, `DecodeError("3 trailing bytes")`); companion `component_instrument_registry_inline_and_negative_reject` passed (`1 passed; 0 failed`).
   - Mutation 2 (`edge_leash_support.rs` `IDX_HAPPY_GHAST_LEASH_HOLDER` `18` -> `19`): target `leash_camel_happy_ghast_stock` failed specifically (`rc=101`); companion `leash_knot_transfer_stock` passed (`1 passed; 0 failed`).

## Vanilla Source Citations (`unz/`)

- `world/item/LeadItem.java:27-79` — `useOn` (`data/minecraft/tags/block/fences.json` / `BlockTags.FENCES`), `bindPlayerMobs` 32^3 search & `>12.0` temp-knot `addFreshEntity` + immediate `discard()`.
- `world/entity/decoration/LeashFenceKnotEntity.java:40-192` & `BlockAttachedEntity.java:42-111` — `[bx,by,bz]` spawn packet (`data=0`), existing-knot reattach, non-sneak retrieve + `notifyLeasheeRemoved` discard, shears on knot, knot attack (`item.lead.untied` + next-tick `tickLeash`), `ticksSinceLastCheck++ >= 100` `survives()` fence break.
- `world/entity/Entity.java:2465-2602` — sneak-transfer (`isSecondaryUseActive` adult `Leashable`), `SHEARS` cutting incoming+outgoing leashes (`PLAYERS` `item.shears.snip`, works in Creative too), Creative `removeLeash()` vs Survival `dropLeash()`, Player ownership guard + non-player re-leash.
- `world/entity/Leashable.java:58-218,315-350` & `Mob.java:1407-1415` — riding exclusion, `!canInteractWithLevel()` drop, `{leash:{UUID:[I;...]}}` `tickCount > 100` delayed drop, elastic `slackDistance` (`6.0` default).
- `world/entity/animal/camel/Camel.java:396-402,572-606` & `happyghast/HappyGhast.java:76,422-429,525-546` — `Camel` elastic stand-up (`idx 20`, `Pose.STANDING`), `HappyGhast` quad-holder `IS_LEASH_HOLDER` (`idx 18`) and `16.0` snap distance.
- `canBeLeashed()` matrix: `Mob.java:1402-1404`, `AbstractBoat.java:58`, `Hoglin.java:88-90,324-326` (`HOSTILE`), `Zoglin.java:163-165` (`HOSTILE`), `Squid.java:90-92`, `Dolphin.java:366-368`, `SulfurCube.java:243-245,289-291,624-626` (`hasBodyItem()`, `NEUTRAL`), `AbstractVillager.java:218-220`, `Turtle.java:289-291`, `Panda.java:326-328`, `AmbientCreature.java:14-16`, `WaterAnimal.java:72-74`.
