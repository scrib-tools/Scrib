//! People as models: the real figure, its clips and the graph, without a window.

use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::ecs::system::RunSystemOnce;
use sf_anim_bevy::{Animator, SkeletonBinding};
use sf_sample::{BodiesPlugin, Dressed, Gait, Other, Worn};

use super::*;

pub(super) fn drawn(app: &mut App) {
    app.init_asset::<Mesh>().init_asset::<StandardMaterial>().init_asset::<SkinnedMeshInverseBindposes>().add_plugins(BodiesPlugin);
}

impl Run {
    /// The level with everyone who has a body dressed.
    pub(super) fn dressed(content: Content) -> Self {
        let mut run = Self::built(content, None, false, drawn);
        let begun = std::time::Instant::now();
        while run.worn().is_empty() {
            assert!(begun.elapsed() < Duration::from_secs(120), "the model never came");
            std::thread::sleep(Duration::from_millis(20));
            run.frames(1);
        }
        run.frames(120);
        run
    }

    pub(super) fn worn(&mut self) -> Vec<Entity> {
        let world = self.app.world_mut();
        world.query_filtered::<Entity, With<Worn>>().iter(world).collect()
    }

    /// The player's model.
    fn mine(&mut self) -> Entity {
        let player = self.player;
        let up = |world: &World, e: Entity| world.get::<ChildOf>(e).map(ChildOf::parent);
        let all = self.worn();
        let world = self.app.world();
        all.into_iter().find(|w| up(world, *w).and_then(|f| up(world, f)) == Some(player)).expect("the player wears a model")
    }

    /// Where a joint is, from the model's own place, as the bones are now.
    fn joint(&self, model: Entity, name: &str) -> Vec3 {
        let world = self.app.world();
        let skeleton = &world.get::<Animator>(model).expect("animated").asset.skeleton;
        let mut at = world.get::<SkeletonBinding>(model).and_then(|b| b.find(skeleton, name)).expect("such a joint");
        let mut point = Vec3::ZERO;
        while at != model {
            point = world.get::<Transform>(at).expect("a bone") .transform_point(point);
            at = world.get::<ChildOf>(at).expect("bones hang on the model").parent();
        }
        world.get::<Transform>(model).expect("placed").transform_point(point)
    }

    /// How far the left foot is ahead of the right one.
    pub(super) fn apart(&self, model: Entity) -> f32 {
        self.joint(model, "foot_l").z - self.joint(model, "foot_r").z
    }

    /// How far one foot swings past the other within a second; a stance with one foot ahead is no swing.
    fn stride(&mut self, model: Entity) -> f32 {
        let (least, most) = (0..60).map(|_| {
            self.frames(1);
            self.apart(model)
        }).fold((f32::MAX, f32::MIN), |(lo, hi), z| (lo.min(z), hi.max(z)));
        most - least
    }
}

#[test]
fn everyone_with_a_body_record_wears_the_model_at_their_own_height() {
    let mut run = Run::dressed(Content::load("start").expect("the sample's files load"));
    assert_eq!(run.worn().len(), 7, "the player, Ann, Ben, Finn, Gwen, the brute and the thief; the post has none");
    let world = run.app.world_mut();
    assert_eq!(world.query::<&Dressed>().iter(world).count(), 7);
    let skinned: Vec<_> = world.query::<(&SkinnedMesh, &Mesh3d, &MeshMaterial3d<StandardMaterial>)>().iter(world).collect();
    assert!(!skinned.is_empty() && skinned.iter().all(|(s, ..)| !s.joints.is_empty()));
    let colours = world.run_system_once(|used: Query<&MeshMaterial3d<StandardMaterial>, With<SkinnedMesh>>, all: Res<Assets<StandardMaterial>>| {
        used.iter().filter_map(|m| all.get(&m.0)).map(|m| format!("{:?}", m.base_color)).collect::<std::collections::BTreeSet<_>>().len()
    }).expect("runs");
    assert_eq!(colours, 8, "one for each of the seven, and the joints' own");
    let mine = run.mine();
    let (head, foot) = (run.joint(mine, "Head"), run.joint(mine, "foot_l"));
    assert!(head.y > 1.3 && head.y < 1.8 && foot.y > 0.0 && foot.y < 0.25, "it stands: head {head}, foot {foot}");
}

#[test]
fn the_legs_go_when_the_player_goes_and_rest_when_they_rest() {
    let mut run = Run::dressed(Content::load("start").expect("the sample's files load"));
    let mine = run.mine();
    let rest = run.stride(mine);
    run.key(KeyCode::KeyW, true);
    run.frames(30);
    let going = run.stride(mine);
    run.key(KeyCode::KeyW, false);
    run.frames(90);
    let again = run.stride(mine);
    assert!(rest < 0.05 && again < 0.05 && going > 0.5, "swing: {rest}, going {going}, then {again}");
    let knee = run.joint(mine, "calf_l").z;
    assert!(run.joint(mine, "ball_l").z > run.joint(mine, "foot_l").z && knee.is_finite(), "the toes point where it faces");
}

#[test]
fn one_more_body_is_a_record_of_a_mod() {
    let folder = tempfile::tempdir().expect("a folder");
    let file = |path: &str, text: &str| {
        let path = folder.path().join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
        std::fs::write(path, text).expect("a file");
    };
    let record = |id: &str, model: &str| format!("[define(kind: \"sample.body\", id: \"{id}\", value: (model: \"{model}\", graph: \"animation/person.animgraph.ron\", root: Some(\"root\")))]");
    file("mod.toml", "id = \"posts\"\nname = \"Posts\"\nversion = \"1.0.0\"\n[content]\nassets = [\"assets\"]\nrecords = [\"records/\"]\n");
    file("assets/records/post.ron", &record("sample/post", "models/person.glb"));
    let mut run = Run::dressed(Content::load_mod(folder.path(), "start").expect("the mod loads"));
    assert_eq!(run.worn().len(), 8);
    let refused = || SamplePlugin::new(Content::load_mod(folder.path(), "start").expect("the mod loads")).err().expect("refused");
    file("assets/records/post.ron", &record("sample/post", "models/none.glb"));
    assert!(refused().contains("models/none.glb"));
    file("assets/records/post.ron", &record("sample/nobody", "models/person.glb"));
    assert!(refused().contains("sample/nobody"));
}

/// Other players wear the bodies marked for them in turn; who finds none is left as they were drawn.
#[test]
fn the_others_wear_what_the_records_have_for_them() {
    let folder = tempfile::tempdir().expect("a folder");
    std::fs::create_dir_all(folder.path().join("assets/records")).expect("a folder");
    let file = |path: &str, text: &str| std::fs::write(folder.path().join(path), text).expect("a file");
    file("mod.toml", "id = \"guests\"\nname = \"Guests\"\nversion = \"1.0.0\"\n[content]\nassets = [\"assets\"]\nrecords = [\"records/\"]\n");
    let painted = |records: &str| {
        file("assets/records/guests.ron", records);
        let mut run = Run::dressed(Content::load_mod(folder.path(), "start").expect("the mod loads"));
        let world = run.app.world_mut();
        let others = [0, 1, 2].map(|nth| world.spawn((Other { nth, colour: [1.0, 0.0, 1.0] }, Gait::default(), Transform::default(), Visibility::default())).id());
        run.frames(2);
        let world = run.app.world_mut();
        let coloured: Vec<Entity> = world.query::<(&ChildOf, &MeshMaterial3d<StandardMaterial>)>().iter(world)
            .filter(|(_, m)| world.resource::<Assets<StandardMaterial>>().get(&m.0).is_some_and(|m| m.base_color == Color::srgb(1.0, 0.0, 1.0)))
            .filter_map(|(of, _)| world.get::<ChildOf>(of.parent()).map(ChildOf::parent)).collect();
        others.map(|o| world.get::<Dressed>(o).map(|_| coloured.contains(&o)))
    };
    let plain = "[define(kind: \"sample.body\", id: \"guests/plain\", value: (model: \"models/person.glb\", graph: \"animation/person.animgraph.ron\", root: Some(\"root\"), others: true))]";
    assert_eq!(painted(plain), [Some(false), Some(true), Some(false)], "the unpainted one, the player's in their colour, and round again");
    let none = "[patch(kind: \"sample.body\", id: \"sample/player\", set: {\"others\": false})]";
    assert_eq!(painted(none), [None; 3]);
}
