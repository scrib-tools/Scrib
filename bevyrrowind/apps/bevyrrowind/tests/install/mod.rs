//! The made-up install: a village, a farm a ride away, three rooms on flat land, their people, one errand, and boxes for every model.

use std::path::Path;

use tes3::esp::{
    Birthsign, Cell, CellFlags, Class, ClassFlags, Creature, CreatureData, Dialogue, DialogueInfo, DialogueType2, Door, FileType, Filter, FilterComparison, FilterType, FilterValue, GameSetting, GameSettingValue, Header, Landscape, LandscapeFlags, LandscapeTexture, MiscItem, Npc, Plugin, QuestState, Race, RaceFlags, Reference, Skill, SkillId, Static, TES3Object, TextureIndices,
    TravelDestination, VertexHeights,
};
use tes3::nif::glam::{Mat3, Vec2, Vec3};
use tes3::nif::{NiAVObject, NiExtraData, NiGeometry, NiGeometryData, NiKeyframeController, NiKeyframeData, NiLinPosKey, NiLink, NiNode, NiObject, NiObjectNET, NiPosData, NiPosKey, NiSequenceStreamHelper, NiStream, NiStringExtraData, NiTextKey, NiTextKeyExtraData, NiTimeController, NiTriBasedGeom, NiTriBasedGeomData, NiTriShape, NiTriShapeData};

/// The game's first village and the office a new player leaves.
const VILLAGE: &str = "Seyda Neen";
const OFFICE: &str = "Seyda Neen, Census and Excise Office";
const SHOP: &str = "Seyda Neen, Arrille's Tradehouse";
/// Where the errand leads.
const FARM: &str = "Made Farm";
const BARN: &str = "Made Barn";
/// The farm's square, from the village's: its land is in the same made-up corner of the world.
const FARM_OFF: (i32, i32) = (2, 2);
/// The village's square of the world.
const GRID: (i32, i32) = (-2, -9);
const SQUARE: f32 = 8192.0;

/// The game's rules ask for each.
const SKILLS: [SkillId; 27] = [
    SkillId::Block, SkillId::Armorer, SkillId::MediumArmor, SkillId::HeavyArmor, SkillId::BluntWeapon, SkillId::LongBlade, SkillId::Axe, SkillId::Spear, SkillId::Athletics, SkillId::Enchant, SkillId::Destruction, SkillId::Alteration, SkillId::Illusion, SkillId::Conjuration, SkillId::Mysticism, SkillId::Restoration, SkillId::Alchemy, SkillId::Unarmored, SkillId::Security, SkillId::Sneak, SkillId::Acrobatics, SkillId::LightArmor, SkillId::ShortBlade, SkillId::Marksman, SkillId::Mercantile, SkillId::Speechcraft, SkillId::HandToHand,
];

/// Writes it to `root`.
pub fn write(root: &Path) {
    let data = root.join("Data Files");
    let put = |path: &str, bytes: Vec<u8>| {
        let at = data.join(path);
        std::fs::create_dir_all(at.parent().expect("a folder")).expect("a folder");
        std::fs::write(at, bytes).expect("a file");
    };
    put("Morrowind.esm", content());
    std::fs::write(root.join("Morrowind.ini"), "[Game Files]\nGameFile0=Morrowind.esm\n").expect("a file");
    put("meshes/made/house.nif", boxes(&[(Vec3::new(0.0, 0.0, 150.0), Vec3::new(200.0, 200.0, 150.0))]));
    put("meshes/made/door.nif", boxes(&[(Vec3::new(0.0, 0.0, 64.0), Vec3::new(32.0, 4.0, 64.0))]));
    put("meshes/made/rat.nif", boxes(&[(Vec3::new(0.0, 0.0, 12.0), Vec3::new(10.0, 24.0, 12.0))]));
    put("meshes/made/cup.nif", boxes(&[(Vec3::ZERO, Vec3::splat(6.0))]));
    for ground in ["_land_default", "made_ground"] {
        put(&format!("textures/{ground}.tga"), grey());
    }
    for body in ["base_anim", "base_anim_female", "base_animkna", "base_anim.1st", "base_anim_female.1st", "base_animkna.1st"] {
        put(&format!("meshes/{body}.nif"), skeleton());
        put(&format!("meshes/x{body}.kf"), clips("Bip01", Vec3::new(0.0, 0.0, 66.0)));
    }
    put("meshes/made/xrat.kf", clips("Root", Vec3::ZERO));
    let (floor, wall) = (Vec3::new(300.0, 300.0, 8.0), 100.0);
    put(
        "meshes/made/room.nif",
        boxes(&[
            (Vec3::new(0.0, 0.0, -8.0), floor),
            (Vec3::new(0.0, 0.0, 208.0), floor),
            (Vec3::new(300.0, 0.0, wall), Vec3::new(8.0, 300.0, wall)),
            (Vec3::new(-300.0, 0.0, wall), Vec3::new(8.0, 300.0, wall)),
            (Vec3::new(0.0, 300.0, wall), Vec3::new(300.0, 8.0, wall)),
            (Vec3::new(0.0, -300.0, wall), Vec3::new(300.0, 8.0, wall)),
        ]),
    );
}

/// Boxes, each by its middle and its half size.
fn boxes(all: &[(Vec3, Vec3)]) -> Vec<u8> {
    let mut stream = NiStream::new();
    let children = all.iter().map(|&(at, half)| solid(&mut stream, at, half)).collect();
    let root = stream.insert(NiNode { base: named("Root"), children, ..NiNode::default() });
    stream.roots.push(root.cast::<NiObject>());
    stream.save_bytes().expect("a model")
}

/// A plain texture (TGA, 24 bit).
fn grey() -> Vec<u8> {
    const SIDE: u8 = 64;
    let mut file = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, SIDE, 0, SIDE, 0, 24, 0];
    file.resize(file.len() + usize::from(SIDE) * usize::from(SIDE) * 3, 128);
    file
}

/// A person's bones, each by its parent and its place from there: standing, arms down and out, facing +y.
const BONES: [(&str, &str, [f32; 3]); 20] = [
    ("Bip01", "", [0.0, 0.0, 66.0]),
    ("Bip01 Pelvis", "Bip01", [0.0; 3]),
    ("Bip01 Spine", "Bip01 Pelvis", [0.0, 0.0, 8.0]),
    ("Bip01 Spine1", "Bip01 Spine", [0.0, 0.0, 10.0]),
    ("Bip01 Spine2", "Bip01 Spine1", [0.0, 0.0, 10.0]),
    ("Bip01 Neck", "Bip01 Spine2", [0.0, 0.0, 14.0]),
    ("Bip01 Head", "Bip01 Neck", [0.0, 0.0, 6.0]),
    ("Clavicle", "Bip01 Neck", [3.0, 0.0, -2.0]),
    ("UpperArm", "Clavicle", [9.0, 0.0, 0.0]),
    ("Forearm", "UpperArm", [12.0, 0.0, -14.0]),
    ("Hand", "Forearm", [10.0, 0.0, -12.0]),
    ("Finger0", "Hand", [1.0, 3.0, -2.0]),
    ("Finger01", "Finger0", [1.0, 1.0, -2.0]),
    ("Finger1", "Hand", [4.0, 0.0, -5.0]),
    ("Finger11", "Finger1", [1.0, 0.0, -2.0]),
    ("Thigh", "Bip01 Pelvis", [6.0, 0.0, -2.0]),
    ("Calf", "Thigh", [0.0, 0.5, -30.0]),
    ("Foot", "Calf", [0.0, -1.0, -30.0]),
    ("Toe0", "Foot", [0.0, 8.0, -3.0]),
    ("Toe0Nub", "Toe0", [0.0, 3.0, 0.0]),
];

/// [`BONES`] as a model without a mesh; what is not named `Bip01` there has a left (-x) and a right one.
fn skeleton() -> Vec<u8> {
    fn under(stream: &mut NiStream, parent: &str, side: Option<(char, f32)>) -> Vec<NiLink<NiAVObject>> {
        let mut links = Vec::new();
        for (name, _, at) in BONES.iter().filter(|(_, p, _)| *p == parent) {
            let sides = if name.starts_with("Bip01") { vec![None] } else { side.map_or(vec![Some(('L', -1.0)), Some(('R', 1.0))], |s| vec![Some(s)]) };
            for side in sides {
                let children = under(stream, name, side);
                let (name, across) = side.map_or(((*name).to_owned(), 1.0), |(letter, across)| (format!("Bip01 {letter} {name}"), across));
                let base = NiAVObject { translation: Vec3::new(at[0] * across, at[1], at[2]), ..named(&name) };
                links.push(stream.insert(NiNode { base, children, ..NiNode::default() }).cast());
            }
        }
        links
    }
    let mut stream = NiStream::new();
    let children = under(&mut stream, "", None);
    let root = stream.insert(NiNode { base: named("Root"), children, ..NiNode::default() });
    stream.roots.push(root.cast::<NiObject>());
    stream.save_bytes().expect("a skeleton")
}

/// What a body does, by the names the game's animation graphs ask for; ways to go come on top ([`groups`]).
const STANDS: [&str; 29] = [
    "Idle", "Idle2", "Idle3", "Idle4", "Idle5", "Idle6", "Idle7", "Idle8", "Idle9", "IdleSneak", "IdleSwim", "IdleSpell", "Jump", "Torch", "Hit1", "Hit2", "Hit3", "Hit4", "Hit5", "Death1", "Death2", "Death3", "Death4", "Death5", "Knockdown", "Knockout",
    "SwimDeath", "SwimKnockdown", "SwimKnockout",
];

/// Without clips the bake makes no graph, and without a graph nobody has a body.
fn groups() -> Vec<String> {
    let ways = ["Walk", "Run", "Sneak", "SwimWalk", "SwimRun"].into_iter().flat_map(|gait| ["Forward", "Back", "Left", "Right"].map(|way| format!("{gait}{way}")));
    let turns = ["TurnLeft", "TurnRight", "SwimTurnLeft", "SwimTurnRight", "SpellTurnLeft", "SpellTurnRight"];
    STANDS.into_iter().chain(turns).map(str::to_owned).chain(ways).collect()
}

/// [`groups`], each a second of standing still, with one bone keyed, where it rests.
fn clips(bone: &str, at: Vec3) -> Vec<u8> {
    let mut stream = NiStream::new();
    let groups = groups();
    let last = f32::from(u8::try_from(groups.len()).expect("few groups"));
    let key = |time: f32, group: &str, mark: &str| NiTextKey { time, value: format!("{group}: {mark}") };
    let keys = groups.iter().zip(0_u8..).flat_map(|(group, i)| {
        let from = f32::from(i);
        [(0.0, "Start"), (0.1, "Loop Start"), (0.8, "Loop Stop"), (0.9, "Stop")].map(|(after, mark)| key(from + after, group, mark))
    });
    let keys = keys.collect();
    let places = [0.0, last].map(|time| NiLinPosKey { time, value: at }).to_vec();
    let data = NiKeyframeData { translations: NiPosData { keys: NiPosKey::LinKey(places), ..NiPosData::default() }, ..NiKeyframeData::default() };
    let data = stream.insert(data);
    let base = NiTimeController { stop_time: last, ..NiTimeController::default() };
    let controller = stream.insert(NiKeyframeController { base, data }).cast();
    let next = stream.insert(NiStringExtraData { value: bone.into(), ..NiStringExtraData::default() }).cast();
    let extra_data = stream.insert(NiTextKeyExtraData { base: NiExtraData { next, ..NiExtraData::default() }, keys }).cast();
    let root = stream.insert(NiSequenceStreamHelper { base: NiObjectNET { extra_data, controller, ..NiObjectNET::default() } });
    stream.roots.push(root.cast::<NiObject>());
    stream.save_bytes().expect("clips")
}

fn named(name: &str) -> NiAVObject {
    NiAVObject { base: NiObjectNET { name: name.into(), ..NiObjectNET::default() }, rotation: Mat3::IDENTITY, ..NiAVObject::default() }
}

fn solid(stream: &mut NiStream, at: Vec3, half: Vec3) -> NiLink<NiAVObject> {
    let (mut vertices, mut normals, mut uvs, mut triangles) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for out in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z] {
        let side = if out.z == 0.0 { Vec3::Z } else { Vec3::X };
        let up = out.cross(side);
        let first = u16::try_from(vertices.len()).expect("few corners");
        for (u, v) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            vertices.push(at + (out + side * u + up * v) * half);
            normals.push(out);
            uvs.push(Vec2::new(u, v) * 0.5 + 0.5);
        }
        triangles.extend([[first, first + 1, first + 2], [first, first + 2, first + 3]]);
    }
    let base = NiGeometryData { vertices, normals, uv_sets: uvs, ..NiGeometryData::default() };
    let data = stream.insert(NiTriShapeData { base: NiTriBasedGeomData { base }, triangles, ..NiTriShapeData::default() });
    let base = NiGeometry { base: named("Box"), geometry_data: data.cast(), ..NiGeometry::default() };
    stream.insert(NiTriShape { base: NiTriBasedGeom { base } }).cast()
}

#[allow(clippy::cast_precision_loss)] // small squares
fn content() -> Vec<u8> {
    let (x, y) = (GRID.0 as f32 * SQUARE + 4000.0, GRID.1 as f32 * SQUARE + 4000.0);
    let farm = (x + FARM_OFF.0 as f32 * SQUARE, y + FARM_OFF.1 as f32 * SQUARE);
    // Who a new player is by default (`records/chargen.ron`).
    let mut race = Race { id: "Dark Elf".into(), name: "Dark Elf".into(), ..Race::default() };
    race.data.flags = RaceFlags::PLAYABLE;
    (race.data.height, race.data.weight) = ([1.0; 2], [1.0; 2]);
    let all = [&mut race.data.strength, &mut race.data.intelligence, &mut race.data.willpower, &mut race.data.agility, &mut race.data.speed, &mut race.data.endurance, &mut race.data.personality, &mut race.data.luck];
    for a in all {
        *a = [40; 2];
    }
    let mut class = Class { id: "Spellsword".into(), name: "Fighter".into(), ..Class::default() };
    class.data.flags = ClassFlags::PLAYABLE;
    let mut objects = vec![
        Header { file_type: FileType::Esm, version: 1.3, ..Header::default() }.into(),
        race.into(),
        class.into(),
        Birthsign { id: "Lady's Favor".into(), name: "A Sign".into(), ..Birthsign::default() }.into(),
        Npc { id: "player".into(), name: "Player".into(), race: "Dark Elf".into(), class: "Spellsword".into(), ..Npc::default() }.into(),
        Class { id: "Trader".into(), name: "Trader".into(), ..Class::default() }.into(),
        still("made_house", "made\\house.nif"),
        still("made_room", "made\\room.nif"),
        door("made_door"),
        door("CharGen Exit Door"),
        MiscItem { id: "made_cup".into(), name: "Cup".into(), mesh: "made\\cup.nif".into(), ..MiscItem::default() }.into(),
        MiscItem { id: "gold_001".into(), name: "Gold".into(), mesh: "made\\cup.nif".into(), ..MiscItem::default() }.into(),
        GameSetting { id: "sTravel".into(), value: GameSettingValue::String("Travel".into()), ..GameSetting::default() }.into(),
        rat(),
        LandscapeTexture { id: "made_ground".into(), index: 0, file_name: "made_ground.tga".into(), ..LandscapeTexture::default() }.into(),
        Npc { id: "arrille".into(), name: "Arrille".into(), race: "Dark Elf".into(), class: "Trader".into(), ..Npc::default() }.into(),
        Npc {
            id: "made_driver".into(),
            name: "Driver".into(),
            race: "Dark Elf".into(),
            class: "Trader".into(),
            travel_destinations: vec![TravelDestination { translation: [farm.0, farm.1 - 700.0, 0.0], rotation: [0.0; 3], cell: String::new() }],
            ..Npc::default()
        }
        .into(),
        room(OFFICE, vec![placed(1, "made_room", [0.0; 3]), leads(placed(2, "CharGen Exit Door", [0.0, 290.0, 0.0]), "", [x, y - 600.0, 0.0])]),
        room(SHOP, vec![
            placed(3, "made_room", [0.0; 3]),
            leads(placed(4, "made_door", [0.0, 290.0, 0.0]), "", [x, y - 300.0, 0.0]),
            placed(5, "arrille", [0.0, -100.0, 0.0]),
            placed(6, "made_cup", [100.0, 0.0, 6.0]),
        ]),
        room(BARN, vec![
            placed(9, "made_room", [0.0; 3]),
            leads(placed(10, "made_door", [0.0, 290.0, 0.0]), "", [farm.0, farm.1 - 300.0, 0.0]),
            placed(11, "made_rat", [0.0, -100.0, 0.0]),
        ]),
    ];
    objects.extend(errand());
    objects.extend(SKILLS.map(|skill_id| Skill { skill_id, ..Skill::default() }.into()));
    for (dx, dy) in (-2..=2).flat_map(|dx| (-2..=2).map(move |dy| (dx, dy))) {
        let grid = (GRID.0 + dx, GRID.1 + dy);
        let mut cell = Cell::default();
        cell.data.grid = grid;
        if (dx, dy) == (0, 0) {
            cell.name = VILLAGE.into();
            hold(&mut cell, vec![placed(7, "made_house", [x, y, 0.0]), leads(placed(8, "made_door", [x, y - 204.0, 0.0]), SHOP, [0.0, 200.0, 0.0])]);
        }
        if (dx, dy) == (0, 0) {
            hold(&mut cell, vec![placed(12, "made_driver", [x + 500.0, y - 500.0, 0.0])]);
        }
        if (dx, dy) == FARM_OFF {
            cell.name = FARM.into();
            hold(&mut cell, vec![placed(13, "made_house", [farm.0, farm.1, 0.0]), leads(placed(14, "made_door", [farm.0, farm.1 - 204.0, 0.0]), BARN, [0.0, 200.0, 0.0])]);
        }
        objects.push(cell.into());
        objects.push(land(grid));
    }
    Plugin { objects }.save_bytes().expect("a content file")
}

/// The errand: the trader gives it with money for the ride, and pays once the rat in the barn is dead. Each topic's lines in the order they are tried.
fn errand() -> Vec<TES3Object> {
    const QUEST: &str = "made_errand";
    let when = |filter_type, id: &str, least| Filter { filter_type, id: id.into(), comparison: FilterComparison::GreaterEqual, value: FilterValue::Integer(least), ..Filter::default() };
    let line = |id: &str, prev: &str, who: &str, filters: Vec<Filter>, text: &str, does: &str| {
        let filters = filters.into_iter().zip(0..).map(|(f, index)| Filter { index, ..f }).collect();
        let mut info = DialogueInfo { id: id.into(), prev_id: prev.into(), speaker_id: who.into(), filters, text: text.into(), script_text: does.into(), ..DialogueInfo::default() };
        (info.data.speaker_rank, info.data.player_rank) = (-1, -1);
        info
    };
    let entry = |stage: i32, text: &str, quest_state| {
        let mut info = DialogueInfo { id: format!("made_entry_{stage}"), text: text.into(), quest_state, ..DialogueInfo::default() };
        info.data.disposition = stage;
        info
    };
    let topics = [
        (QUEST, DialogueType2::Journal, vec![
            entry(0, "An Errand", Some(QuestState::Name)),
            entry(10, "A rat is in the barn of the farm.", None),
            entry(50, "The rat is dead and I was paid.", Some(QuestState::Finished)),
        ]),
        ("Greeting 0", DialogueType2::Greeting, vec![
            line("made_hello_1", "", "arrille", vec![], "I may have an errand for you.", ""),
            line("made_hello_2", "made_hello_1", "made_driver", vec![], "Where to?", ""),
        ]),
        ("errand", DialogueType2::Topic, vec![
            line("made_paid", "", "arrille", vec![when(FilterType::Journal, QUEST, 50)], "You did it already.", ""),
            line("made_pay", "made_paid", "arrille", vec![when(FilterType::Journal, QUEST, 10), when(FilterType::Dead, "made_rat", 1)], "It is dead. Here is your pay.", "Journal \"made_errand\" 50\nPlayer->AddItem \"gold_001\" 200"),
            line("made_wait", "made_pay", "arrille", vec![when(FilterType::Journal, QUEST, 10)], "It still lives.", ""),
            line("made_job", "made_wait", "arrille", vec![], "Kill the rat in the barn. This is for the ride.", "Journal \"made_errand\" 10\nPlayer->AddItem \"gold_001\" 100"),
        ]),
    ];
    topics.into_iter().flat_map(|(id, dialogue_type, lines)| {
        let head: TES3Object = Dialogue { id: id.into(), dialogue_type, ..Dialogue::default() }.into();
        std::iter::once(head).chain(lines.into_iter().map(TES3Object::from))
    }).collect()
}

fn rat() -> TES3Object {
    let data = CreatureData { level: 1, strength: 10, agility: 10, speed: 10, endurance: 10, health: 10, fatigue: 10, ..CreatureData::default() };
    Creature { id: "made_rat".into(), name: "Rat".into(), mesh: "made\\rat.nif".into(), data, ..Creature::default() }.into()
}

fn still(id: &str, mesh: &str) -> TES3Object {
    Static { id: id.into(), mesh: mesh.into(), ..Static::default() }.into()
}

fn door(id: &str) -> TES3Object {
    Door { id: id.into(), name: "Door".into(), mesh: "made\\door.nif".into(), ..Door::default() }.into()
}

fn placed(refr_index: u32, id: &str, translation: [f32; 3]) -> Reference {
    Reference { refr_index, id: id.into(), translation, ..Reference::default() }
}

fn leads(from: Reference, cell: &str, translation: [f32; 3]) -> Reference {
    Reference { destination: Some(TravelDestination { translation, rotation: [0.0; 3], cell: cell.into() }), ..from }
}

fn hold(cell: &mut Cell, all: Vec<Reference>) {
    cell.references.extend(all.into_iter().map(|r| ((r.mast_index, r.refr_index), r)));
}

fn room(name: &str, all: Vec<Reference>) -> TES3Object {
    let mut cell = Cell { name: name.into(), ..Cell::default() };
    cell.data.flags = CellFlags::IS_INTERIOR;
    hold(&mut cell, all);
    cell.into()
}

/// Flat, a little above the sea.
fn land(grid: (i32, i32)) -> TES3Object {
    Landscape {
        grid,
        landscape_flags: LandscapeFlags::USES_VERTEX_HEIGHTS_AND_NORMALS | LandscapeFlags::USES_TEXTURES,
        vertex_heights: VertexHeights { offset: 0.0, data: Box::new([[0; 65]; 65]) },
        texture_indices: TextureIndices { data: Box::new([[1; 16]; 16]) },
        ..Landscape::default()
    }
    .into()
}
