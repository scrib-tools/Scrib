//! `BG-361`, `BG-363` over the real install (skipped without one): locked chests and doors of the game's own cells, a
//! player with a lockpick equipped, the ray on them. The prompt reads "Pick lock", the E key opens the lock, E then
//! opens the object; with the key in the bag E uses the key and the pick is not spent. No use is written by hand.

use std::sync::Arc;

use bevy_asset::{AssetServer, UntypedHandle};
use bevy_math::{DVec3, IVec3, Quat, Vec3};
use mw_game_core::player::{ButtonEdges, InteractButtons};
use mw_interaction_bevy::FurnitureDefs;
use mw_interaction_bevy::index::FurnitureHook;
use mw_player_bevy::{Focus, FocusHit, FocusRay, FocusTarget, PromptExtras, activatable};
use mw_rpg::{MwEquipRules, MwSlot, item_health};
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::UseApproved;
use sf_rpg::Attrs;
use sf_script_bevy::sf_script::Handle;
use sf_script_bevy::{Placed, ScriptPlacements};
use sf_world::{IndexedPlacement, Placement, PlacementClass, PlacementFlags, RecordRef, WorldspaceId};
use sf_world_bevy::{ActivateCx, LoadedModel, PlacementSpawner, SpawnCx};

use super::*;
use crate::tests_locks::thief;

const PICK: &str = "pick_journeyman_01";

struct Nothing;

impl PlacementSpawner for Nothing {
    fn spawn(&self, _: &mut World, _: &SpawnCx<'_>, _: &IndexedPlacement) -> u32 {
        0
    }
    fn prepare(&self, _: &AssetServer, _: &IndexedPlacement, _: Option<&LoadedModel>) -> Option<UntypedHandle> {
        None
    }
}

/// The install's records with the base mod's interaction file.
fn content() -> Option<RecordDb> {
    let mut db = tests::install_db()?;
    sf_interaction::data::register_kinds(&mut db).expect("interaction kinds");
    let src = db.add_source("mw", &[]);
    let text = mw_base::GAME.text("records/interaction.ron");
    let outcome = sf_records::apply_record_file(&mut db, src, &text, sf_records::RecordFormat::Ron).expect("interaction.ron parses");
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    Some(db)
}

/// The first locked, untrapped ref of the game whose base is a `kind` (`CONT`, `DOOR`) and whose level is in reach of
/// the pick; `keyed`: one that has a key.
fn find(db: &RecordDb, kind: &str, keyed: bool) -> (PlacementId, String, Option<RecordId>) {
    let mut found = Vec::new();
    for (_, cell) in db.iter::<Cell>() {
        for (&(source, refr), r) in &cell.references {
            let base = RecordId::new(&clean(&r.id));
            let is = if kind == "DOOR" {
                db.get::<tes3::esp::Door>(&base).is_some_and(|d| !d.name.is_empty())
            } else {
                db.get::<tes3::esp::Container>(&base).is_some_and(|c| !c.name.is_empty())
            };
            let level = r.lock_level.is_some_and(|l| (1..=50).contains(&l));
            let key = r.key.as_deref().filter(|k| !k.is_empty()).map(|k| RecordId::new(&clean(k)));
            if is && level && r.trap.as_deref().is_none_or(str::is_empty) && key.is_some() == keyed {
                found.push(((source, refr), base.as_str().to_owned(), key));
            }
        }
    }
    found.sort();
    let ((source, refr), base, key) = found.into_iter().next().unwrap_or_else(|| panic!("a locked {kind}, key {keyed}"));
    (mw_world::ids::placement_id(&db.source(SourceId(source)).name, refr), base, key)
}

/// What `mw_player_bevy`'s focus ray writes each frame for the object in front of the player.
#[derive(Resource)]
struct Ray(FocusTarget);

#[allow(clippy::needless_pass_by_value)] // system parameters
fn ray(ray: Res<Ray>, mut focus: ResMut<Focus>) {
    focus.hit = Some(FocusHit { handle: ray.0.handle, distance: ray.0.distance });
    focus.target = Some(ray.0.clone());
}

/// The thief in front of `object` (its cell resident), the pick equipped, `key` in the bag.
fn before(db: &Arc<RecordDb>, kind: &str, object: PlacementId, base: &str, key: Option<&RecordId>) -> App {
    let mut app = thief(db, 100.0);
    mw_interaction_bevy::add_with_defs(&mut app, FurnitureDefs::default());
    mw_interaction_bevy::data::insert_records(&mut app, db);
    app.init_resource::<Approved>().add_systems(Update, gather_approved.after(ActivationSystems::Default));
    let placement = IndexedPlacement {
        placement: Placement {
            id: object,
            base: RecordRef::new(kind, base),
            model: None,
            transform: WorldTransform { pos: WorldPos::from_f64(DVec3::ZERO), rotation: Quat::IDENTITY, scale: Vec3::ONE },
            class: PlacementClass::Static,
            flags: PlacementFlags::empty(),
        },
        radius: 0.5,
    };
    let worldspace = WorldspaceId::new("test");
    let world = app.world_mut();
    let cell_entity = world.spawn_empty().id();
    let cx = ActivateCx { worldspace: &worldspace, cell: IVec3::ZERO, cell_entity, discard: false };
    let hook: Arc<dyn PlacementSpawner> = Arc::new(Nothing);
    if kind == "DOOR" {
        mw_interaction_bevy::DoorHook(hook).activate(world, &cx, &placement);
    } else {
        FurnitureHook(hook).activate(world, &cx, &placement);
    }
    let placed = Placed { record: base.into(), worldspace: "test".into(), position: [0.0; 3], radius: 0.5 };
    world.resource_mut::<ScriptPlacements>().loaded.insert(Handle(object.0), placed);

    let loadout = &mut world.resource_mut::<Rpg>().state.pc.loadout;
    let pick = loadout.add(RecordId::new(PICK), 1, Attrs::new()).expect("a pick");
    MwEquipRules::from_records(db).equip(loadout, pick).expect("in the right hand");
    if let Some(key) = key {
        loadout.add(key.clone(), 1, Attrs::new()).expect("the key");
    }
    let (name, verb) = activatable(db, base).expect("it has a prompt");
    let target = FocusTarget { handle: Handle(object.0), record: base.into(), name, verb: verb.map(Into::into), distance: 1.0, extras: PromptExtras::default() };
    app.insert_resource(Ray(target)).add_systems(Update, ray.in_set(FocusRay));
    idle(&mut app, 4);
    app
}

#[derive(Resource, Default)]
struct Approved(Vec<Option<TagId>>);

fn gather_approved(mut out: ResMut<Approved>, mut approved: MessageReader<UseApproved>) {
    out.0.extend(approved.read().map(|u| u.verb));
}

fn frame(app: &mut App, use_btn: ButtonEdges) {
    *app.world_mut().resource_mut::<InteractButtons>() = InteractButtons { use_btn, ..InteractButtons::default() };
    app.update();
    app.world_mut().run_schedule(FixedUpdate);
}

fn idle(app: &mut App, frames: usize) {
    for _ in 0..frames {
        frame(app, ButtonEdges::default());
    }
}

/// A tap of E, and the frames its answer takes.
fn tap(app: &mut App) {
    frame(app, ButtonEdges { down: true, pressed: true, released: false });
    frame(app, ButtonEdges { down: false, pressed: false, released: true });
    idle(app, 6);
}

fn prompt(app: &App) -> Option<String> {
    app.world().resource::<Focus>().target.as_ref()?.verb.as_deref().map(str::to_owned)
}

fn locked(app: &App, object: PlacementId) -> bool {
    app.world().resource::<ObjectLaws>().get(object).and_then(|l| l.lock.as_ref()).is_some_and(|l| l.locked)
}

fn uses_left(app: &App) -> Option<i32> {
    let pc = &app.world().resource::<Rpg>().state.pc;
    pc.loadout.inventory().get(pc.loadout.slot(MwSlot::CarriedRight.id())?).map(|s| item_health(&s.attrs, 25))
}

#[test]
fn e_on_a_real_locked_chest_or_door_picks_it_and_the_key_wins_over_the_pick() {
    let Some(db) = content().map(Arc::new) else { return };
    let open = TagId::of("open");
    for kind in ["CONT", "DOOR"] {
        let (object, base, _) = find(&db, kind, false);
        let mut app = before(&db, kind, object, &base, None);
        assert!(locked(&app, object), "{base}: the game's own lock");
        assert_eq!(prompt(&app).as_deref(), Some("Pick lock"), "{base}");
        assert!(app.world().resource::<Focus>().target.as_ref().is_some_and(|t| !t.name.is_empty()), "{base}: the prompt names the thing");
        let full = uses_left(&app);
        let mut taps = 0;
        while locked(&app, object) && taps < 40 {
            tap(&mut app);
            taps += 1;
        }
        println!("{kind} {base}: open after {taps} taps, uses {full:?} -> {:?}", uses_left(&app));
        assert!(!locked(&app, object), "{base}: E never opened the lock");
        assert!(!app.world().resource::<Approved>().0.contains(&Some(open)), "{base}: picking is not opening");
        assert_ne!(prompt(&app).as_deref(), Some("Pick lock"), "{base}: nothing left to pick");
        tap(&mut app);
        assert!(app.world().resource::<Approved>().0.contains(&Some(open)), "{base}: E opens it now: {:?}", app.world().resource::<Approved>().0);

        let (object, base, key) = find(&db, kind, true);
        let mut app = before(&db, kind, object, &base, key.as_ref());
        assert!(locked(&app, object), "{base}: the game's own lock");
        let full = uses_left(&app);
        assert_ne!(prompt(&app).as_deref(), Some("Pick lock"), "{base}: the key is in the bag");
        tap(&mut app);
        assert!(!locked(&app, object), "{base}: E used the key");
        assert_eq!(uses_left(&app), full, "{base}: the pick is not spent");
    }
}
