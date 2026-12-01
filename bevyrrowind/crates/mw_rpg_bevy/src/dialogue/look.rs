//! `player.look.*` in the game host (DQ-43b, dialogue-checks.md "Morrowind"): the
//! `mw.look.attire_full_gold` tunable, bound live onto [`Rpg`]'s [`mw_rpg::MwLookRules`]; the
//! fact itself is answered by `View::look` (`dialogue.rs`) from the player's loadout, or from the
//! `player` record's outfit while nothing is worn (scaffold `StartingClothesFallback`, as
//! `PcClothingModifier`).

use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{Def, Net, Scope, Source, Unit, def};

use super::Rpg;
use mw_rpg::MwLookRules;

/// `mw.look.attire_full_gold`: the gold value at which a worn piece looks its finest (100).
pub const ATTIRE_FULL_GOLD: Def<f32> = def!(float "mw.look.attire_full_gold" = 1000.0)
    .range(50.0, 50000.0)
    .unit(Unit::None)
    .help("Gold value at which a worn piece of clothing or armour looks its finest to NPCs (player.look.attire, log scale)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay);

impl Rpg {
    /// Rebuilds how items look for `full_gold` ([`ATTIRE_FULL_GOLD`]); a no-op when unchanged.
    #[expect(clippy::float_cmp, reason = "a no-op only for the exact value already used")]
    pub fn set_look_full_gold(&mut self, full_gold: f32) {
        if self.content.look_full_gold == full_gold {
            return;
        }
        self.content.look = MwLookRules::from_records(&self.content.records, f64::from(full_gold));
        self.content.look_full_gold = full_gold;
    }
}

/// Registers the tunable (called by `dialogue::add`).
pub(crate) fn add(app: &mut bevy_app::App) {
    let _ = app.add_tunable(&ATTIRE_FULL_GOLD).bind_resource(|rpg: &mut Rpg, v| rpg.set_look_full_gold(v));
}

#[cfg(test)]
mod tests {
    //! `player.look.attire` through the host's `MwView` (headless, synthetic records): the
    //! outer layer shows, taking it off shows what is under at once, and the `player` record's
    //! outfit stands in while nothing is worn.
    use std::sync::Arc;

    use mw_rpg::look::look_value;
    use mw_rpg::{MwEquipRules, MwView, NoSheets};
    use sf_records::RecordDb;
    use sf_rpg::rules::{FactPath, FactSpec, FactTable, FactValue, NoResolver};
    use sf_rpg::{Attrs, PlayerId};
    use tes3::esp::{Clothing, ClothingData, ClothingType, FixedString, Npc};

    use super::super::{View, id};
    use super::*;

    fn clothing(db: &mut RecordDb, src: sf_records::SourceId, name: &str, clothing_type: ClothingType, value: u16) {
        let c = Clothing { id: name.into(), data: ClothingData { clothing_type, value, ..Default::default() }, ..Default::default() };
        db.define(src, id(name), c).unwrap();
    }

    fn attire_path() -> FactPath {
        let mut table = FactTable::new();
        let k = table.intern("player.look.attire", &NoResolver).unwrap();
        match table.spec(k) {
            Some(FactSpec::Player(p)) => p.clone(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_player_looks_as_the_outer_layer_and_the_record_outfit_stands_in() {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        clothing(&mut db, src, "shirt", ClothingType::Shirt, 10);
        clothing(&mut db, src, "robe", ClothingType::Robe, 500);
        clothing(&mut db, src, "shoes", ClothingType::Shoes, 4);
        let player = Npc { id: "player".into(), inventory: vec![(1, FixedString("shoes".into()))], ..Default::default() };
        db.define(src, id("player"), player).unwrap();
        let mut rpg = Rpg::new(Arc::new(db)).unwrap();
        let path = attire_path();
        let look = |rpg: &Rpg, player: PlayerId| {
            let v = View { c: &rpg.content, s: &rpg.state, g: &rpg.script_locals, sheets: &NoSheets };
            v.look(player, &path)
        };
        let full = f64::from(ATTIRE_FULL_GOLD.default_value());
        // Five zones: head, torso, legs, feet, hands.
        let mean = |values: &[f32]| FactValue::Float(values.iter().sum::<f32>() / 5.0);

        // Nothing worn yet: the `player` record's shoes stand in.
        assert_eq!(look(&rpg, PlayerId::HOST), mean(&[look_value(4, full)]));
        let rules = MwEquipRules::from_records(&rpg.content.records);
        let wear = |rpg: &mut Rpg, item: &str| {
            let stack = rpg.state.pc.loadout.add(id(item), 1, Attrs::new()).unwrap();
            rules.equip(&mut rpg.state.pc.loadout, stack).unwrap();
        };
        wear(&mut rpg, "shirt");
        assert_eq!(look(&rpg, PlayerId::HOST), mean(&[look_value(10, full)]), "the shirt alone, the record's shoes gone");
        wear(&mut rpg, "robe");
        let robe = look_value(500, full);
        assert_eq!(look(&rpg, PlayerId::HOST), mean(&[robe, robe]), "the robe covers torso and legs");
        let robe_slot = mw_rpg::MwSlot::Robe.id();
        assert_eq!(rpg.state.pc.loadout.unequip(robe_slot), Some(id("robe")));
        assert_eq!(look(&rpg, PlayerId::HOST), mean(&[look_value(10, full)]), "the shirt shows again at once");
        // Co-op guests have no loadout here yet.
        assert_eq!(look(&rpg, PlayerId::new(1).unwrap()), FactValue::Missing);
        // The tunable rebuilds the values live.
        rpg.set_look_full_gold(10.0);
        assert_eq!(look(&rpg, PlayerId::HOST), mean(&[look_value(10, 10.0)]));
        assert!((look_value(10, 10.0) - sf_rpg::look::FULL).abs() < 1e-4, "10 gold is full at 10");
    }
}
