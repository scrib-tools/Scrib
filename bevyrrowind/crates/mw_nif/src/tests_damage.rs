use std::time::Duration;

use tes3::nif::{NiAVObject, NiKeyframeController, NiLink, NiObject, NiStringExtraData};

use super::*;
use crate::Model;

/// `f` on its own thread: a walk that never ends fails the test instead of hanging it.
fn in_time<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(f()));
    rx.recv_timeout(Duration::from_secs(20)).expect("never ended")
}

fn damaged(stream: NiStream) -> &'static str {
    match in_time(move || crate::convert(stream)) {
        Err(ModelError::Damaged(why)) => why,
        other => panic!("not refused: {:?}", other.map(|m: Model| m.nodes.len())),
    }
}

fn node(stream: &mut NiStream, children: Vec<NiLink<NiAVObject>>) -> NiLink<NiNode> {
    stream.insert(NiNode { children, ..NiNode::default() })
}

fn root(stream: &mut NiStream, link: NiLink<NiNode>) {
    stream.roots.push(link.cast::<NiObject>());
}

#[test]
fn a_node_below_itself_is_refused() {
    let mut s = NiStream::new();
    let inner = node(&mut s, vec![]);
    let outer = node(&mut s, vec![inner.cast()]);
    s.get_mut(inner).unwrap().children.push(outer.cast());
    root(&mut s, outer);
    assert_eq!(damaged(s), "a node is its own parent");
}

#[test]
fn a_loop_of_controllers_is_refused() {
    let mut s = NiStream::new();
    let (a, b) = (s.insert(NiKeyframeController::default()), s.insert(NiKeyframeController::default()));
    s.get_mut(a).unwrap().base.next = b.cast();
    s.get_mut(b).unwrap().base.next = a.cast();
    let top = node(&mut s, vec![]);
    s.get_mut(top).unwrap().base.base.controller = a.cast();
    root(&mut s, top);
    assert_eq!(damaged(s), "its controllers form a loop");
}

#[test]
fn a_loop_of_extra_data_is_refused() {
    let mut s = NiStream::new();
    let a = s.insert(NiStringExtraData::default());
    s.get_mut(a).unwrap().base.next = a.cast();
    let top = node(&mut s, vec![]);
    s.get_mut(top).unwrap().base.base.extra_data = a.cast();
    root(&mut s, top);
    assert_eq!(damaged(s), "its extra data forms a loop");
}

#[test]
fn a_graph_too_deep_or_too_wide_is_refused_and_a_shared_part_is_not() {
    let tower = |levels: usize, twice: bool| {
        let mut s = NiStream::new();
        let mut top = node(&mut s, vec![]);
        for _ in 1..levels {
            top = node(&mut s, if twice { vec![top.cast(), top.cast()] } else { vec![top.cast()] });
        }
        root(&mut s, top);
        s
    };
    assert_eq!(damaged(tower(5000, false)), "its nodes are nested too deep");
    assert_eq!(damaged(tower(60, true)), "its nodes repeat too often");
    assert_eq!(crate::convert(tower(MAX_DEPTH, false)).unwrap().nodes.len(), MAX_DEPTH);
    assert_eq!(crate::convert(tower(4, true)).unwrap().nodes.len(), 15);
}

#[test]
fn a_cut_or_overlong_file_is_an_error() {
    let mut s = NiStream::new();
    let top = node(&mut s, vec![]);
    root(&mut s, top);
    let bytes = s.save_bytes().unwrap();
    assert!(crate::load(&bytes).is_ok());
    for end in 0..bytes.len() {
        assert!(crate::load(&bytes[..end]).is_err(), "cut at {end}");
    }
    let mut huge = bytes;
    huge[COUNT_AT..COUNT_AT + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(crate::load(&huge), Err(ModelError::Damaged(_))));
}
