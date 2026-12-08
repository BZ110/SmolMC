//! Server resource pack (World residual pass, slice `edge_wres_net`).
//! Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/dedicated/DedicatedServerProperties.java` `getServerPackInfo`
//!   (218-258): an empty `resource-pack` means no pack; the hash is
//!   `resource-pack-sha1` as given (an invalid one only logs a warning);
//!   the prompt is `resource-pack-prompt` parsed as a JSON text component
//!   (`parseResourcePackPrompt`, 202-216); the id is `UUID.fromString(
//!   resource-pack-id)`; `require-resource-pack` gives `isRequired`.
//! - Emission: `server/network/ServerConfigurationPacketListenerImpl.java`
//!   (130-132) adds `ServerResourcePackConfigurationTask`, which sends
//!   `ClientboundResourcePackPushPacket(id, url, hash, isRequired,
//!   Optional.ofNullable(prompt))` in the CONFIGURATION phase and finishes
//!   on a terminal `ServerboundResourcePackPacket` (141-146,
//!   `Action.isTerminal`: every action except ACCEPTED and DOWNLOADED).
//!   The only other emitters of ResourcePackPush / ResourcePackPop are in
//!   `server/commands/ServerPackCommand.java`, which is registered only
//!   with debug flags, so a dedicated server never pushes or pops a pack
//!   in Play.
//! - `server/network/ServerCommonPacketListenerImpl.java`
//!   `handleResourcePackResponse` (109-116), shared by the configuration
//!   and the Play listener: if the action is DECLINED and
//!   `MinecraftServer.isResourcePackRequired()` (1475-1477), disconnect
//!   with `multiplayer.requiredTexturePrompt.disconnect`. The packet's id
//!   is not compared with the pack's; other actions are ignored.
//! - `ClientboundResourcePackPushPacket.STREAM_CODEC`: UUID, STRING_UTF8
//!   url, `stringUtf8(40)` hash, BOOL required, optional
//!   `TRUSTED_CONTEXT_FREE_STREAM_CODEC` prompt; a literal without style
//!   collapses to a string tag (`ComponentSerialization`,
//!   `tryCollapseToString`).
//!
//! HARNESS: the join answers the configuration-phase push with
//! SUCCESSFULLY_LOADED (`AutoReply::resource_pack`, opt-in, see
//! `world-edge_wres-harness.patch`); the push is recorded raw in
//! `ClientState::resource_pack_pushes`. Play-phase replies are sent by the
//! test. SmolMC has no `server.properties`: its side fails at
//! `edge_wres_support::smolmc_options` (MISSING FUNCTIONALITY).
use super::edge_waudit_cmd_support::disconnect_reason;
use super::edge_waudit_net_support::{resource_pack, sync};
use super::edge_wres_net_support::{decode_push, uuid_bytes};
use super::edge_wres_support::dual_with;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Nbt;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::stock::StockOptions;
use crate::vanilla_likeness::harness::{AutoReply, Client, fmt_events};

const URL: &str = "http://127.0.0.1:9/vl-pack.zip";
const SHA1: &str = "0123456789abcdef0123456789abcdef01234567";
const ID: &str = "4f1d6a1e-3c2b-4a5d-9e8f-0a1b2c3d4e5f";
/// An id unrelated to the pack (the handler ignores it).
const OTHER: [u8; 16] = [0x5a; 16];

/// `ServerboundResourcePackPacket.Action` ordinals.
const SUCCESSFULLY_LOADED: i32 = 0;
const DECLINED: i32 = 1;
const FAILED_DOWNLOAD: i32 = 2;

fn pack(required: bool, prompt: Option<&str>) -> StockOptions {
    let mut o = StockOptions::default()
        .property("resource-pack", URL)
        .property("resource-pack-sha1", SHA1)
        .property("resource-pack-id", ID)
        .property(
            "require-resource-pack",
            if required { "true" } else { "false" },
        );
    if let Some(p) = prompt {
        o = o.property("resource-pack-prompt", p);
    }
    o
}

async fn join_accepting(b: &Backend, name: &str) -> Client {
    let c = b
        .join_with(
            name,
            AutoReply {
                resource_pack: Some(SUCCESSFULLY_LOADED),
                ..AutoReply::default()
            },
        )
        .await;
    b.quiet().await;
    c
}

/// VANILLA: module docs.
/// EXPECT (required pack with prompt `"VlPackPrompt"`): exactly one
///   configuration-phase push with id `ID`, url `URL`, hash `SHA1`,
///   required true and prompt the string tag "VlPackPrompt"; the join then
///   completes; in Play, FAILED_DOWNLOAD (any id) is ignored (nothing
///   before the sentinel ack, connection open) and DECLINED with an
///   unrelated id disconnects with `multiplayer.requiredTexturePrompt
///   .disconnect`.
/// DETECTS: push fields wrong or missing, the join stalling on the pack,
///   disconnecting on non-DECLINED actions, comparing the id, no disconnect
///   on a declined required pack.
async fn required_pack(b: &Backend) {
    let c = join_accepting(b, "WresPackReq").await;
    let pushes = c.st().resource_pack_pushes.clone();
    assert_eq!(pushes.len(), 1, "configuration-phase pushes");
    let p = decode_push(&pushes[0]);
    assert_eq!(
        (p.id, p.url.as_str(), p.hash.as_str(), p.required),
        (uuid_bytes(ID), URL, SHA1, true),
        "push (id, url, hash, required)"
    );
    assert_eq!(
        p.prompt.map(|t| t.0),
        Some(Nbt::String("VlPackPrompt".into())),
        "push prompt"
    );
    assert!(
        c.st().position.is_some(),
        "join completed after SUCCESSFULLY_LOADED"
    );

    let m = c.mark();
    c.send(resource_pack(OTHER, FAILED_DOWNLOAD));
    let ev = sync(b, &c, m).await;
    assert!(
        ev.iter().all(|e| !matches!(e.pkt, Cb::Disconnect { .. })),
        "FAILED_DOWNLOAD must not disconnect:\n{}",
        fmt_events(&ev)
    );

    let m = c.mark();
    c.send(resource_pack(OTHER, DECLINED));
    let reason = disconnect_reason(b, &c, m, "required pack declined").await;
    assert_eq!(
        reason.translate_key(),
        Some("multiplayer.requiredTexturePrompt.disconnect"),
        "disconnect reason {:?}",
        reason.0
    );
}

/// VANILLA: module docs.
/// EXPECT (optional pack, no prompt): one push with required false and no
///   prompt; in Play, DECLINED is ignored (nothing before the sentinel ack,
///   connection healthy).
/// DETECTS: disconnecting on an optional pack, a prompt invented when none
///   is configured.
async fn optional_pack(b: &Backend) {
    let c = join_accepting(b, "WresPackOpt").await;
    let pushes = c.st().resource_pack_pushes.clone();
    assert_eq!(pushes.len(), 1, "configuration-phase pushes");
    let p = decode_push(&pushes[0]);
    assert_eq!(
        (
            p.id,
            p.url.as_str(),
            p.hash.as_str(),
            p.required,
            p.prompt.is_none()
        ),
        (uuid_bytes(ID), URL, SHA1, false, true),
        "push (id, url, hash, required, no prompt)"
    );
    let m = c.mark();
    c.send(resource_pack(uuid_bytes(ID), DECLINED));
    let ev = sync(b, &c, m).await;
    assert!(
        ev.iter().all(|e| !matches!(e.pkt, Cb::Disconnect { .. })),
        "DECLINED of an optional pack must not disconnect:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual_with! {
    required_pack_push_fields_and_play_decline_disconnects
        => required_pack() [pack(true, Some("\"VlPackPrompt\""))];
    optional_pack_push_fields_and_play_decline_is_ignored
        => optional_pack() [pack(false, None)];
}
