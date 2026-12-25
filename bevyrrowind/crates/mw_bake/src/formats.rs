//! Whether this build can read what an older or newer one prepared (BG-590).
//!
//! A bake knows its products by content and makes anew what a new format asks for, but only when it runs. A start compares the
//! content alone, which an update of the game leaves as it was: the products are then there, and nobody can read them.

use sf_bake::{Manifest, ProductKey, Store};

/// Reads a product of a step whole, or says why not.
type Read = fn(&[u8]) -> Result<(), String>;

/// The steps whose products carry a format of their own and without which people, animals or the ground under them are missing.
/// A step that joins them needs a line here and nothing else.
const READ: [(&str, Read); 9] = [
    (sf_anim_graph::steps::ANIMGRAPH_COMPILE, |b| told(sf_anim_graph::CompiledGraph::from_bytes(b))),
    (sf_anim::steps::SKELETON_COOK, |b| told(sf_anim::Skeleton::from_bytes(b))),
    (sf_anim::steps::ANIM_COOK, |b| told(sf_anim::Clip::from_bytes(b))),
    (sf_anim::steps::ANIM_RETARGET, |b| told(sf_anim::Clip::from_bytes(b))),
    (sf_anim::steps::RIG_PROFILE, |b| told(sf_anim::RigProfile::from_bytes(b))),
    (sf_controller::steps::COLLISION_COOK, |b| told(sf_controller::CollisionMesh::from_bytes(b))),
    (sf_model::steps::MeshCookStep::ID, |b| told(sf_model::Cooked::from_bytes(b))),
    (sf_physics::steps::BODY_COOK, |b| told(sf_physics::BodyShape::from_bytes(b))),
    (sf_ragdoll::RAGDOLL_COOK, |b| told(sf_ragdoll::RagdollDef::from_bytes(b))),
];

fn told<T, E: std::fmt::Display>(read: Result<T, E>) -> Result<(), String> {
    read.map(drop).map_err(|e| e.to_string())
}

/// The first of `manifest`'s products that this build cannot read, in words; `None` when it reads one of each kind.
///
/// One product a kind is read, for a bake makes all of a kind anew when its format changes. A step the manifest does not have, or
/// a product whose file is gone, says nothing about formats.
#[must_use]
pub fn unreadable(store: &Store, manifest: &Manifest) -> Option<String> {
    READ.iter().find_map(|(step, read)| {
        let (key, digest) = manifest.products.range(ProductKey::new(*step, "")..).next().filter(|(key, _)| key.step == *step)?;
        let why = read(&store.get(digest).ok()?).err()?;
        Some(format!("{key:?}: {why}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A store with one product of `step`, and its list.
    fn with(step: &str, bytes: &[u8]) -> (tempfile::TempDir, Store, Manifest) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let mut made = Manifest::default();
        made.products.insert(ProductKey::new(step, "a"), store.put(bytes, true).unwrap());
        // Neighbours in the order of the list, which nobody asks about.
        for other in ["aaa", "zzz"] {
            made.products.insert(ProductKey::new(other, "x"), store.put(b"anything", true).unwrap());
        }
        (dir, store, made)
    }

    #[test]
    fn data_of_another_format_is_told_and_todays_is_not() {
        let mesh = sf_controller::CollisionMesh::default().to_bytes();
        let step = sf_controller::steps::COLLISION_COOK;
        let (_dir, store, made) = with(step, &mesh);
        assert_eq!(unreadable(&store, &made), None);
        let mut other = mesh;
        other[4] = other[4].wrapping_add(1);
        let (_dir, store, made) = with(step, &other);
        let why = unreadable(&store, &made).expect("another format");
        assert!(why.contains(step) && why.contains("version"), "{why}");
    }

    #[test]
    fn every_kind_is_looked_at_and_what_is_not_there_says_nothing() {
        for (step, _) in READ {
            let (_dir, store, made) = with(step, b"old");
            assert!(unreadable(&store, &made).is_some_and(|why| why.contains(step)), "{step}");
        }
        let (_dir, store, mut made) = with("other.step", b"old");
        assert_eq!(unreadable(&store, &made), None);
        // Its file is gone.
        made.products.insert(ProductKey::new(READ[0].0, "a"), sf_bake::Digest::of(b"never stored"));
        assert_eq!(unreadable(&store, &made), None);
    }
}
