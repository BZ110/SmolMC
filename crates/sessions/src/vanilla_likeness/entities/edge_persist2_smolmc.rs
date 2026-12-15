//! SmolMC witness for `entities::edge_persist2_*`: verifies non-mob entity
//! creation / persistence gap across `WorldSave::checkpoint` + `Server::start_with_save`
//! restart cleanly and without duplicate overlap with `edge_persist_smolmc`.

use super::edge_persist2_support::Rig;
use crate::vanilla_likeness::entities::edge_drops_support::cmd;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::vanilla;

const OP: &str = "Persist2Sm";

/// VANILLA: `world/entity/Entity.java:2241` (`Entity.saveWithoutId`) +
/// `world/entity/decoration/ArmorStand.java:56` (`extends LivingEntity`) +
/// `world/level/chunk/storage/EntityStorage.java:31`: non-mob entities spawned
/// in the world survive server checkpoint & restart.
/// EXPECT: summoning an `armor_stand` in survival arena and restarting preserves
/// the tracked entity.
/// DETECTS: missing non-mob summon / missing `WorldSave` entity section on SmolMC.
#[tokio::test(start_paused = true)]
async fn armor_stand_persists_across_smolmc_restart() {
    let mut r = Rig::smolmc("persist2_nonmob").await;
    let c = r.join(OP).await;
    if let Backend::SmolMc(s) = r.b() {
        s.grant_operator(&c).await;
    }
    cmd(
        r.b(),
        &c,
        "summon minecraft:armor_stand 2.5 64 2.5 {NoGravity:1b}",
        "commands.summon.success",
    )
    .await;
    let ty = vanilla::entity_type("armor_stand");
    super::edge_persist_support::wait(r.b(), &c, 40, "armor_stand paired pre-restart", |st| {
        st.entities.values().any(|e| e.kind == ty)
    })
    .await;
    let mut restarted = r.restart(vec![c], &[OP]).await;
    let c = restarted.clients.remove(0);
    super::edge_persist_support::wait(r.b(), &c, 40, "armor_stand persists across restart", |st| {
        st.entities.values().any(|e| e.kind == ty)
    })
    .await;
    c.assert_healthy();
}
