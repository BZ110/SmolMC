//! G13 / M46. Fish capture and component transfer. Awaiting validation.
use super::edge_spawn_support::pairing_value;
use super::edge_tax_amphibian_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Nbt, Rd, Wr};
use crate::vanilla_likeness::harness::packets::{Cb, Component, MetaValue, Stack, out, read_stack};
use crate::vanilla_likeness::vanilla;

const OP: &str = "FishBucket";
const DATA: &str = "bucket_entity_data";
// TropicalFish.java:62-75,239-255,302-311. Large base 1, index 5
// (clayfish), blue 11 and red 14 (world/item/DyeColor.java:33).
const PATTERN: i32 = 1 | (5 << 8);
const PACKED: i32 = PATTERN | (11 << 16) | (14 << 24);
const COLORS: &[(&str, i32)] = &[
    ("tropical_fish/pattern", PATTERN),
    ("tropical_fish/base_color", 11),
    ("tropical_fish/pattern_color", 14),
];

fn component<'a>(stack: &'a Stack, key: &str) -> &'a Component {
    let wanted = vanilla::component_id(key);
    let values: Vec<_> = stack
        .components
        .iter()
        .filter(|(k, _)| *k == wanted)
        .map(|(_, v)| v)
        .collect();
    assert_eq!(values.len(), 1, "expected exactly one {key} on {stack:?}");
    values[0]
}

/// VANILLA: world/entity/Bucketable.java:35-130, animal/fish classes
/// AbstractFish.java:37-78,129-146 and Cod, Pufferfish, Salmon, TropicalFish
/// getBucketItemStack. An empty bucket is rejected. A water bucket saves
/// health and true flags, discards the living target and replaces the stack.
/// PATH: interact → mobInteract → bucketMobPickup → saveToBucketTag, then
/// use item → BucketItem.use → MobBucketItem.java:36-65. EntityType.java:
/// 117-129,174-184 applies implicit components AFTER finalizeSpawn. Fish
/// restore default data before setFromBucket(true) and tracking.
/// EXPECT: exactly one capture, the species bucket, then a new entity of
/// the same kind with health 2, NoAI and FromBucket. Salmon.java:93-144,
/// 157-164 transfers size. TropicalFish.java:147-182 copies three separate
/// components. Pufferfish.java:58-95 saves PuffState to world data only,
/// so the released fish pairs with its default (omitted) state.
/// WHY: Entity defines 8 accessors, LivingEntity 7, Mob one, AbstractFish
/// one. Health is 9, mob flags 15, FromBucket 16 and species state 17.
/// ServerEntity.java:97,337-341 sends non-default values on pairing.
/// DETECTS: wrong hand gate, lost flags, refilled health, swapped colours,
/// stale IDs, randomized release and leaking transient puff state.
/// LIMITS: single survival actor. The absence of empty_fish is actor-only
/// (MobBucketItem.playEmptySound excludes the user).
async fn round_trip(
    b: &Backend,
    kind: &str,
    extra: &str,
    initial: Option<i32>,
    released: Option<i32>,
    components: &[(&str, i32)],
) {
    let c = rig(b, OP, [8.5, 64.0, 8.5]).await;
    pen2(b, 8, 8).await;
    water_cell(b, &c, 9, 9).await;
    gamerule(b, &c, "spawn_mobs", "false").await;
    let mark = c.mark();
    let nbt = format!("{{NoAI:1b,PersistenceRequired:1b,Health:2.0f{extra}}}");
    let (_, id, _, _) = summon_wait_trim(b, &c, kind, [9.5, 63.5, 9.5], &nbt).await;
    let before = c.events_since(mark);
    assert_eq!(
        pairing_value(&before, id, 9),
        Some(MetaValue::Float(2.0)),
        "{kind} initial health"
    );
    assert_eq!(
        pairing_value(&before, id, 16),
        None,
        "{kind} unexpectedly from bucket"
    );
    assert_eq!(
        pairing_value(&before, id, 17),
        initial.map(MetaValue::Int),
        "{kind} initial variant"
    );
    b.set_hotbar0(&c, OP, Some(("bucket", 1))).await;
    let m = c.mark();
    poke(b, &c, id).await;
    super::edge_interact_support::refresh_hand(b, &c).await;
    let denied = c.events_since(m);
    assert!(
        removed_at(&denied, id).is_none()
            && sounds_named(&denied, "item.bucket.fill_fish").is_empty(),
        "empty bucket captured {kind}: {denied:?}"
    );
    assert_eq!(
        (slot(&c, 36).name(), slot(&c, 36).count),
        ("bucket", 1),
        "{kind}: empty hand item changed"
    );

    b.set_hotbar0(&c, OP, Some(("water_bucket", 1))).await;
    let m = c.mark();
    poke(b, &c, id).await;
    let cap = await_event(b, &c, m, 10, "fish pickup discard", |ev| {
        removed_at(ev, id).is_some()
    })
    .await;
    let fill = sounds_named(&cap, "item.bucket.fill_fish");
    assert!(
        matches!(
            fill.as_slice(),
            [(
                _,
                Cb::Sound {
                    source: 6,
                    volume: 1.0,
                    pitch: 1.0,
                    ..
                }
            )]
        ),
        "{kind} expected one fill sound at NEUTRAL(6) 1/1, got {fill:?}"
    );
    super::edge_interact_support::refresh_hand(b, &c).await;
    let full = slot(&c, 36);
    assert_eq!(
        (full.item, full.count),
        (vanilla::item_id(&format!("{kind}_bucket")), 1),
        "wrong filled stack {full:?}"
    );
    let Component::Nbt(tag) = component(&full, DATA) else {
        panic!("expected bucket compound: {full:?}")
    };
    for (key, value) in [
        ("Health", Nbt::Float(2.0)),
        ("NoAI", Nbt::Byte(1)),
        ("PersistenceRequired", Nbt::Byte(1)),
    ] {
        assert_eq!(tag.get(key), Some(&value), "{kind} lost {key}: {tag:?}");
    }
    for k in [
        "Silent",
        "NoGravity",
        "Glowing",
        "Invulnerable",
        "PuffState",
        "FromBucket",
    ] {
        assert_eq!(tag.get(k), None, "{kind} unexpectedly saved {k}: {tag:?}");
    }
    for &(name, value) in components {
        assert_eq!(
            component(&full, name),
            &Component::VarInt(value),
            "{kind} {name}: {full:?}"
        );
    }

    let m = c.mark();
    c.send(out::use_item(0, 2, -90.0, 60.0));
    let ty = vanilla::entity_type(kind);
    await_event(b, &c, m, 10, "released fish", |ev| {
        !added(ev, ty).is_empty()
    })
    .await;
    super::edge_interact_support::refresh_hand(b, &c).await;
    let rel = c.events_since(m);
    let fish = added(&rel, ty);
    assert_eq!(fish.len(), 1, "{kind} released more than once: {fish:?}");
    let new_id = fish[0].1;
    assert_ne!(new_id, id, "{kind} recycled its discarded id");
    assert_ne!(
        uuid_of(&rel, new_id),
        uuid_of(&before, id),
        "{kind} copied the old UUID"
    );
    // Mob.finalizeSpawn:1184-1193 rolls left-handedness before the
    // bucket restores NoAI. Mob.java:1422-1432 keeps bit 1 independent.
    let flags = pairing_value(&rel, new_id, 15);
    assert!(
        matches!(flags, Some(MetaValue::Byte(bits)) if bits & !2 == 1),
        "{kind}: expected NoAI, only left-handedness may vary, got {flags:?}"
    );
    // Read only the pairing packet. A random spawn size restored to medium
    // can leave index 17 dirty for the next sync (Salmon.java:138-144).
    for (index, want) in [
        (9, Some(MetaValue::Float(2.0))),
        (16, Some(MetaValue::Bool(true))),
        (17, released.map(MetaValue::Int)),
    ] {
        assert_eq!(
            pairing_value(&rel, new_id, index),
            want,
            "released {kind} metadata {index}: {rel:?}"
        );
    }
    assert!(
        sounds_named(&rel, "item.bucket.empty_fish").is_empty(),
        "{kind}: empty sound leaked to actor"
    );
    assert_eq!(
        (slot(&c, 36).name(), slot(&c, 36).count),
        ("bucket", 1),
        "{kind}: wrong hand after release"
    );
    c.assert_healthy();
}

dual! {
    cod_health_and_flags / stock_cod_health_and_flags => round_trip("cod","",None,None,&[]);
    pufferfish_loses_puff / stock_pufferfish_loses_puff => round_trip("pufferfish",",PuffState:2",Some(2),None,&[]);
    salmon_small / stock_salmon_small => round_trip("salmon",",type:small",Some(0),Some(0),&[("salmon/size",0)]);
    salmon_medium / stock_salmon_medium => round_trip("salmon",",type:medium",None,None,&[("salmon/size",1)]);
    salmon_large / stock_salmon_large => round_trip("salmon",",type:large",Some(2),Some(2),&[("salmon/size",2)]);
    tropical_pattern_and_colors / stock_tropical_pattern_and_colors => round_trip("tropical_fish",&format!(",Variant:{PACKED}"),Some(PACKED),Some(PACKED),COLORS);
}

/// VANILLA: ItemStack.OPTIONAL_STREAM_CODEC, DataComponentPatch.STREAM_CODEC,
/// CustomData.java:23 and ByteBufCodecs.java:670-676. Unnamed compound root,
/// then idMapper VarInts. Axolotl.Variant:643 and Salmon.Variant:164 use
/// numeric ids. TropicalFish.Pattern uses its two-byte packed VarInt.
/// EXPECT: consume exactly the typed fields, without reading the sentinel.
/// DETECTS: incorrect component dispatch, swallowed NBT end or byte-sized ids.
/// LIMITS: decoder check only. These bytes do not witness a live capture.
#[test]
fn bucket_component_boundaries() {
    // ByteBufCodecs.COMPOUND_TAG rejects a scalar root.
    let mut bad = Wr::default();
    bad.varint(1)
        .varint(vanilla::item_id("cod_bucket"))
        .varint(1)
        .varint(0)
        .varint(vanilla::component_id(DATA))
        .u8(1)
        .u8(1);
    assert!(
        read_stack(&mut Rd::new(&bad.0)).is_err(),
        "bucket data accepted TAG_Byte"
    );
    for (kind, fields) in [
        ("axolotl_bucket", &[("axolotl/variant", 4)][..]),
        ("salmon_bucket", &[("salmon/size", 2)][..]),
        ("tropical_fish_bucket", COLORS),
    ] {
        let mut w = Wr::default();
        w.varint(1)
            .varint(vanilla::item_id(kind))
            .varint(1 + fields.len() as i32)
            .varint(0)
            .varint(vanilla::component_id(DATA))
            .raw(b"\x0a\x05\x00\x06Health")
            .f32(2.0)
            .u8(0);
        for &(key, value) in fields {
            w.varint(vanilla::component_id(key)).varint(value);
        }
        let bytes = w.u8(0x5a).finish();
        let mut r = Rd::new(&bytes);
        let stack = read_stack(&mut r).expect("valid mob bucket");
        assert_eq!(
            component(&stack, DATA),
            &Component::Nbt(Nbt::Compound(vec![("Health".to_string(), Nbt::Float(2.0))]))
        );
        for &(key, value) in fields {
            assert_eq!(
                component(&stack, key),
                &Component::VarInt(value),
                "{kind} {key}"
            );
        }
        assert_eq!(r.u8().unwrap(), 0x5a, "{kind} overread");
        r.finish().unwrap();
        for cut in 0..bytes.len() - 1 {
            assert!(
                read_stack(&mut Rd::new(&bytes[..cut])).is_err(),
                "{kind} accepted truncated prefix {cut}"
            );
        }
    }
}
