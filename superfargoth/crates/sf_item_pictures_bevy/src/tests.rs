use bevy::prelude::*;
use sf_picture_bevy::PicturePlugin;
use sf_ui_inventory::PictureSubject;

use super::*;

const ICON: u32 = 32;

struct Cells {
    app: App,
    icon: Handle<Image>,
}

fn image(app: &mut App, side: u32) -> Handle<Image> {
    let image = Image { texture_descriptor: wgpu_size(side), ..Image::default() };
    app.world_mut().resource_mut::<Assets<Image>>().add(image)
}

fn wgpu_size(side: u32) -> bevy::render::render_resource::TextureDescriptor<'static> {
    let mut d = Image::default().texture_descriptor;
    (d.size.width, d.size.height) = (side, side);
    d
}

impl Cells {
    fn new() -> Self {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default())).init_asset::<Image>();
        app.add_plugins(PicturePlugin { folder: None });
        // The queue is not driven: these tests are about what is asked and shown.
        app.init_resource::<ItemPictureRules>().insert_resource(ModelStamp(Some(7))).add_systems(PostUpdate, show);
        let icon = image(&mut app, ICON);
        Self { app, icon }
    }

    fn item(&self, model: &str, rank: PictureRank) -> ItemPicture {
        let item = PictureSubject { category: "toy".into(), keywords: Vec::new(), model: Some(model.into()) };
        ItemPicture { item: Some(item), icon: Some(self.icon.clone()), rank }
    }

    fn cell(&mut self, model: &str, rank: PictureRank, size: f32) -> Entity {
        let picture = self.item(model, rank);
        let node = ComputedNode { unrounded_size: Vec2::splat(size), ..ComputedNode::default() };
        self.app.world_mut().spawn((ImageNode::new(self.icon.clone()), picture, node)).id()
    }

    fn step(&mut self) {
        self.app.world_mut().run_schedule(PostUpdate);
    }

    fn waiting(&self) -> Vec<String> {
        self.app.world().resource::<Pictures>().waiting().iter().map(|p| p.model.to_string()).collect()
    }

    /// Draws what waits for `model`.
    fn draw(&mut self, model: &str) -> Handle<Image> {
        let drawn = image(&mut self.app, 100);
        let mut pictures = self.app.world_mut().resource_mut::<Pictures>();
        let picture = pictures.waiting().into_iter().find(|p| p.model.to_string() == model).expect("asked for");
        pictures.put(&picture, drawn.clone());
        drawn
    }

    fn shown(&self, cell: Entity) -> Handle<Image> {
        self.app.world().get::<ImageNode>(cell).unwrap().image.clone()
    }
}

#[test]
fn the_focused_item_is_asked_first_at_the_size_on_the_screen_and_the_icon_stays_until_it_is_there() {
    let mut t = Cells::new();
    let a = t.cell("a.mdl", PictureRank::Cell, 69.6);
    t.cell("b.mdl", PictureRank::FocusedCell, 69.6);
    let big = t.cell("b.mdl", PictureRank::Focused, 300.0);
    let hidden = t.cell("hidden.mdl", PictureRank::Cell, 0.0);
    t.step();
    assert_eq!(t.waiting(), ["b.mdl", "b.mdl", "a.mdl"], "the large one, its cell, then the others; nothing for a hidden node");
    let sizes: Vec<u32> = t.app.world().resource::<Pictures>().waiting().iter().map(|p| p.size.x).collect();
    assert_eq!(sizes, [300, 70, 70]);
    assert_eq!(t.app.world().resource::<Pictures>().waiting()[0].stamp, 7);
    assert!([a, big, hidden].iter().all(|c| t.shown(*c) == t.icon));
    let drawn = t.draw("a.mdl");
    t.step();
    assert_eq!((t.shown(a), t.shown(big)), (drawn, t.icon.clone()));
}

#[test]
fn a_pooled_cell_shows_its_own_item_and_what_scrolled_away_is_forgotten() {
    let mut t = Cells::new();
    let cell = t.cell("a.mdl", PictureRank::Cell, 64.0);
    t.step();
    let a = t.draw("a.mdl");
    t.step();
    assert_eq!(t.shown(cell), a);
    // The grid gives the cell another item: it starts from that item's icon.
    for model in ["b.mdl", "c.mdl"] {
        let next = t.item(model, PictureRank::Cell);
        let icon = t.icon.clone();
        t.app.world_mut().entity_mut(cell).insert((next, ImageNode::new(icon)));
        t.step();
        assert_eq!(t.shown(cell), t.icon);
        assert_eq!(t.waiting(), [model], "one that left the screen is not waited for");
    }
    // Back on the first: there at once.
    let (first, icon) = (t.item("a.mdl", PictureRank::Cell), t.icon.clone());
    t.app.world_mut().entity_mut(cell).insert((first, ImageNode::new(icon)));
    t.step();
    assert_eq!(t.shown(cell), a);
    // The screen closes.
    t.app.world_mut().entity_mut(cell).insert(ItemPicture { item: None, icon: None, rank: PictureRank::Cell });
    t.step();
    assert!(t.waiting().is_empty());
}

#[test]
fn a_saved_rule_changes_the_pictures_on_the_screen() {
    let mut t = Cells::new();
    let cell = t.cell("a.mdl", PictureRank::Cell, 64.0);
    t.step();
    let drawn = t.draw("a.mdl");
    t.step();
    assert_eq!(t.shown(cell), drawn);

    let mut rules = |rows: &str| {
        let mut db = sf_records::RecordDb::new();
        sf_ui_inventory::register_kinds(&mut db).unwrap();
        let source = db.add_source("made-up", &[]);
        assert!(sf_records::apply_record_file(&mut db, source, rows, sf_records::RecordFormat::Ron).unwrap().errors.is_empty());
        t.app.insert_resource(ItemPictureRules(PictureRules::from_db(&db)));
        t.step();
    };
    rules(
        r#"[define(kind: "inv.icon_rule", id: "toys", value: (categories: ["toy"], roll: Some(45.0), lights: Some("dusk"))),
            define(kind: "inv.light_set", id: "dusk", value: (key: (lux: Some(1.0))))]"#,
    );
    rules(r#"[define(kind: "inv.icon_rule", id: "toys", value: (categories: ["toy"], roll: Some(45.0)))]"#);
    let waiting = t.app.world().resource::<Pictures>().waiting();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].view, PictureView { roll_deg: Some(45.0), ..PictureView::default() });
    assert_eq!(t.shown(cell), drawn, "the old picture stays until the new one is there");

    // An icon that is large enough for the rule is shown instead.
    t.app.insert_resource(ItemPictureRules(PictureRules::default()));
    let mut db = sf_records::RecordDb::new();
    sf_ui_inventory::register_kinds(&mut db).unwrap();
    let source = db.add_source("made-up", &[]);
    let row = r#"[define(kind: "inv.icon_rule", id: "toys", value: (min_px: Some(32)))]"#;
    sf_records::apply_record_file(&mut db, source, row, sf_records::RecordFormat::Ron).unwrap();
    t.app.insert_resource(ItemPictureRules(PictureRules::from_db(&db)));
    t.step();
    assert_eq!(t.shown(cell), t.icon);
    assert!(t.waiting().is_empty());
}
