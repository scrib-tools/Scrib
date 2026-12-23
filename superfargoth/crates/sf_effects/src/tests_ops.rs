//! Waiting ops are in saves (`EffectOp`): what the layout of before magic.md M1 wrote is still read.

use crate::*;

/// One of each op that layout had.
fn old_ops() -> Vec<EffectOp> {
    let entry = EffectEntry {
        effect: EffectKey::new("burn"),
        arg: Some(ArgRef::Stat("life".into())),
        range: Range::Touch,
        area: 1.5,
        duration: 2.0,
        magnitude: (3.0, 4.0),
    };
    let entries: EffectList = [entry].into_iter().collect();
    let who = ActorRef::Player(sf_stats::PlayerKey(1));
    let foe = ActorRef::Actor(sf_stats::ActorKey(2));
    vec![
        EffectOp::Inflict {
            source: SourceRef { record: "fire".into(), item: Some(ItemKey(9)) },
            class: SourceClass::ItemCast,
            caster: Some(who),
            entries: entries.clone(),
            flags: InstanceFlags { ignore_reflect: true, ..InstanceFlags::default() },
            rolls: RollSeed(300),
        },
        EffectOp::End { instance: InstanceId(5), reason: EndReason::Unequipped },
        EffectOp::EndBySource { record: "fire".into() },
        EffectOp::Skip { seconds: 8.0 },
        EffectOp::Cast { source: "fire".into(), target: Some(foe), rolls: RollSeed(7) },
        EffectOp::UseItem {
            item: ItemKey(9),
            source: "fire".into(),
            entries,
            cost: Some(1.0),
            charge: None,
            target: None,
            rolls: RollSeed(8),
        },
        EffectOp::Learn { source: "fire".into() },
        EffectOp::Forget { source: "fire".into() },
        EffectOp::Select { source: None },
        EffectOp::Cure { filter: CureFilter::SourceTag(Tag::new("ill")), rolls: RollSeed(6) },
        EffectOp::Invalidate { instance: InstanceId(5), index: 1 },
    ]
}

/// `postcard` of [`old_ops`], written by the build before `Release`, `Land` and `Pulse`.
const OLD_BYTES: &[u8] = &[
    11, 0, 4, 102, 105, 114, 101, 1, 9, 5, 1, 0, 1, 1, 4, 98, 117, 114, 110, 1, 0, 4, 108, 105, 102, 101,
    1, 0, 0, 192, 63, 0, 0, 0, 64, 0, 0, 64, 64, 0, 0, 128, 64, 0, 1, 0, 0, 172, 2, 1, 5, 5,
    2, 4, 102, 105, 114, 101, 3, 0, 0, 0, 65, 4, 4, 102, 105, 114, 101, 1, 1, 2, 7, 5, 9, 4, 102, 105,
    114, 101, 1, 4, 98, 117, 114, 110, 1, 0, 4, 108, 105, 102, 101, 1, 0, 0, 192, 63, 0, 0, 0, 64, 0, 0,
    64, 64, 0, 0, 128, 64, 1, 0, 0, 128, 63, 0, 0, 8, 6, 4, 102, 105, 114, 101, 7, 4, 102, 105, 114, 101,
    8, 0, 9, 1, 3, 105, 108, 108, 6, 10, 5, 1,
];

#[test]
fn ops_waiting_in_an_old_save_are_still_read() {
    assert_eq!(postcard::from_bytes::<Vec<EffectOp>>(OLD_BYTES).unwrap(), old_ops());
    assert_eq!(postcard::to_allocvec(&old_ops()).unwrap(), OLD_BYTES, "and written the same");
}
