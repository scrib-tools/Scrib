//! [`worn_ops`]: a source that landed nothing is tried once per wearing.

use smallvec::smallvec;

use crate::*;

#[test]
fn a_worn_source_is_started_once_until_its_item_was_off() {
    let owner = ActorRef::Actor(sf_stats::ActorKey(1));
    let worn = [WornSource { item: ItemKey(3), source: "band".into(), entries: smallvec![] }];
    let (set, mut started) = (ActiveSet::new(), Vec::new());
    assert_eq!(worn_ops(&set, &worn, &mut started, owner, 1).len(), 1);
    assert!(worn_ops(&set, &worn, &mut started, owner, 2).is_empty());
    assert!(worn_ops(&set, &[], &mut started, owner, 3).is_empty());
    assert_eq!(worn_ops(&set, &worn, &mut started, owner, 4).len(), 1);
}
