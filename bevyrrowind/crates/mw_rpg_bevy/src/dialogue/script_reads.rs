//! What the scripts and the dialogue conditions read of people, spells and factions, and the spells a script gives or takes
//! ([`mw_script::AskFn`], where the `OpenMW` sources stand). Conditions: `mwdialogue/filter.cpp` `getSelectStructInteger`,
//! `getSelectStructBoolean` @ 6b464b5f.

use mw_rpg::{ActorFacts, MwView, Target};
use mw_script::{AskCall, AskFn};
use sf_effects_bevy::EffectCommand;
use sf_effects_bevy::sf_effects::EffectOp;
use sf_records::RecordId;
use sf_rpg::{ConversationCtx, Loadout};
use sf_stats_bevy::sf_stats::StatOwner;
use tes3::esp::{EffectId2, FilterFunction, Spell, SpellType};

use super::{Rpg, View, player_key};

/// What a script did to a book, waiting for [`super::services::teach_spells`].
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SpellOrder {
    owner: StatOwner,
    op: EffectOp,
}

impl SpellOrder {
    pub(super) fn command(self) -> EffectCommand {
        EffectCommand::new(self.owner, vec![self.op])
    }
}

const fn flag(on: bool) -> f64 {
    if on { 1.0 } else { 0.0 }
}

fn wears(loadout: &Loadout, item: &RecordId) -> bool {
    let stacks = loadout.inventory().stacks();
    loadout.equipped().any(|(_, worn)| stacks.iter().any(|s| s.id == worn && s.item == *item))
}

impl View<'_> {
    /// The spells, abilities and diseases of `target`; empty for nobody.
    fn book(&self, ctx: &ConversationCtx, target: &Target) -> &[RecordId] {
        let book = if *target == Target::Player {
            self.sheets.player_book(ctx.player)
        } else {
            self.target(ctx, target).and_then(|key| self.sheets.actor_book(key))
        };
        book.unwrap_or_default()
    }

    fn has_kind(&self, ctx: &ConversationCtx, target: &Target, kind: SpellType) -> bool {
        self.book(ctx, target).iter().any(|s| self.c.records.get::<Spell>(s).is_some_and(|s| s.data.spell_type == kind))
    }

    /// `target` has an ability, curse or disease with `effect`: those always work on whoever has them.
    fn carries_effect(&self, ctx: &ConversationCtx, target: &Target, effect: EffectId2) -> bool {
        let lasting = |s: &&Spell| !matches!(s.data.spell_type, SpellType::Spell | SpellType::Power);
        let mut spells = self.book(ctx, target).iter().filter_map(|s| self.c.records.get::<Spell>(s)).filter(lasting);
        spells.any(|s| s.effects.iter().any(|e| e.magic_effect == effect))
    }

    fn facts_of(&self, ctx: &ConversationCtx, target: &Target) -> Option<&ActorFacts> {
        if *target == Target::Player {
            return Some(&self.c.player);
        }
        self.c.actors.get(&self.target(ctx, target)?).map(|a| &a.facts)
    }

    /// `Random`: thrown anew at each call, by the game's hour and how many were thrown.
    pub(super) fn throw(&self, sides: u32) -> u32 {
        let hour = self.global_value(&RecordId::new("gamehour")).map_or(0, |h| h.as_f32().to_bits());
        self.g.roll(sides, u64::from(hour) << 32)
    }

    pub(super) fn answer(&self, ctx: &ConversationCtx, target: &Target, call: &AskCall) -> Option<f64> {
        let named = |i: usize| RecordId::new(&call.ids[i].key);
        Some(match call.function {
            AskFn::Interior => flag(self.g.now().interior),
            AskFn::Race => flag(self.facts_of(ctx, target).is_some_and(|f| f.race == Some(named(0)))),
            AskFn::Disposition => {
                let key = self.target(ctx, target).filter(|key| self.c.actors.get(key).is_some_and(|a| a.facts.npc));
                key.map_or(0.0, |speaker| f64::from(MwView::disposition(self, &ConversationCtx { speaker, ..ctx.clone() })))
            }
            AskFn::SameFaction => {
                let faction = self.facts_of(ctx, target).and_then(|f| f.faction.as_ref());
                flag(faction.is_some_and(|f| self.player_rank(ctx.player, f).is_some()))
            }
            AskFn::FactionReaction => f64::from(mw_rpg::faction_reaction(&self.c.records, &named(0), &named(1))),
            AskFn::HasSpell => flag(self.book(ctx, target).contains(&named(0))),
            AskFn::CommonDisease => flag(self.has_kind(ctx, target, SpellType::Disease)),
            AskFn::BlightDisease => flag(self.has_kind(ctx, target, SpellType::Blight)),
            AskFn::HasItemEquipped => {
                let item = named(0);
                flag(if *target == Target::Player {
                    wears(&self.s.pc.loadout, &item)
                } else {
                    let key = self.target(ctx, target);
                    key.and_then(|k| self.s.inventories.get(&k)).is_some_and(|inv| wears(&inv.loadout, &item))
                })
            }
            AskFn::Random | AskFn::AddSpell | AskFn::RemoveSpell => return None,
        })
    }

    /// The conditions on who talks to whom, whether they have before, and on the player's diseases; `None`: another one.
    pub(super) fn person_condition(&self, ctx: &ConversationCtx, function: FilterFunction) -> Option<f32> {
        use FilterFunction as F;
        let (player, speaker) = (&self.c.player, self.speaker(ctx)?);
        let on = match function {
            F::PcSex => player.female,
            F::SameSex => speaker.npc && speaker.female == player.female,
            F::SameRace => speaker.npc && speaker.race.is_some() && speaker.race == player.race,
            F::PcCommonDisease | F::PcBlightDisease | F::PcVampire | F::PcCorprus if self.sheets.player_book(ctx.player).is_none() => return None,
            F::PcCommonDisease => self.has_kind(ctx, &Target::Player, SpellType::Disease),
            F::PcBlightDisease => self.has_kind(ctx, &Target::Player, SpellType::Blight),
            F::TalkedToPc => self.s.talked.0.contains(&ctx.speaker) && self.c.first_talk != Some(ctx.speaker),
            F::PcVampire => self.carries_effect(ctx, &Target::Player, EffectId2::Vampirism),
            F::PcCorprus => self.carries_effect(ctx, &Target::Player, EffectId2::Corprus),
            _ => return None,
        };
        Some(if on { 1.0 } else { 0.0 })
    }
}

impl Rpg {
    /// `AddSpell` or `RemoveSpell`, for the next fixed tick. A spell nobody has a record of changes nothing.
    pub(super) fn order_spell(&mut self, ctx: &ConversationCtx, target: &Target, spell: RecordId, learn: bool) {
        if self.content.records.get::<Spell>(&spell).is_none() {
            bevy_log::warn!("result scripts: no spell {spell}");
            return;
        }
        let owner = if *target == Target::Player {
            player_key(ctx.player).map(StatOwner::Player)
        } else {
            self.content.target(ctx, target, &self.script_locals).map(StatOwner::Actor)
        };
        let op = if learn { EffectOp::Learn { source: spell } } else { EffectOp::Forget { source: spell } };
        self.spell_orders.extend(owner.map(|owner| SpellOrder { owner, op }));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use mw_rpg::MwSheets;
    use sf_records::RecordDb;
    use sf_rpg::{ActorKey, Attrs, PlayerId};
    use sf_stats_bevy::sf_stats::Sheet;
    use tes3::esp::{Effect, Faction, Npc, SpellData};

    use super::super::id;
    use super::*;

    /// No stats, but the player carries a made-up blight.
    struct Sick(Vec<RecordId>);

    impl MwSheets for Sick {
        fn table(&self) -> Option<&mw_stats::MwTable> {
            None
        }
        fn player(&self, _: PlayerId) -> Option<&Sheet> {
            None
        }
        fn actor(&self, _: ActorKey) -> Option<&Sheet> {
            None
        }
        fn player_book(&self, _: PlayerId) -> Option<&[RecordId]> {
            Some(&self.0)
        }
    }

    const HEALER: ActorKey = ActorKey(7);

    fn game() -> Rpg {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        for (name, spell_type) in [("grey cough", SpellType::Blight), ("warm hands", SpellType::Spell)] {
            let data = SpellData { spell_type, ..SpellData::default() };
            db.define(src, id(name), Spell { id: name.into(), data, ..Spell::default() }).unwrap();
        }
        for (name, spell_type, magic_effect) in [
            ("night blood", SpellType::Ability, EffectId2::Vampirism),
            ("make blood", SpellType::Spell, EffectId2::Vampirism),
            ("slow rot", SpellType::Disease, EffectId2::Corprus),
        ] {
            let data = SpellData { spell_type, ..SpellData::default() };
            let effects = vec![Effect { magic_effect, ..Effect::default() }];
            db.define(src, id(name), Spell { id: name.into(), data, effects, ..Spell::default() }).unwrap();
        }
        db.define(src, id("healers"), Faction { id: "healers".into(), ..Faction::default() }).unwrap();
        let healer = Npc { id: "healer".into(), name: "Healer".into(), race: "hillfolk".into(), faction: "healers".into(), ..Npc::default() };
        db.define(src, id("healer"), healer).unwrap();
        let mut rpg = Rpg::new(Arc::new(db)).unwrap();
        assert!(rpg.add_actor(HEALER, &id("healer"), ""));
        rpg
    }

    /// Whether `condition` holds, as a script on the healer reads it.
    fn holds(rpg: &mut Rpg, sheets: &Sick, condition: &str) -> bool {
        let line = format!("if ( {condition} )\nAddTopic \"it holds\"\nendif");
        let said = rpg.run_console(&line, Some(HEALER), sheets).unwrap_or_else(|e| panic!("{condition}: {e}"));
        said.iter().any(|s| s.contains("it holds"))
    }

    #[test]
    fn a_script_reads_people_spells_and_gear() {
        let mut rpg = game();
        let sick = Sick(vec![id("grey cough")]);
        for yes in [
            "Player->GetBlightDisease == 1",
            "Player->GetCommonDisease == 0",
            "Player->GetSpell \"grey cough\" == 1",
            "GetSpell \"grey cough\" == 0",
            "GetRace \"Hillfolk\" == 1",
            "GetRace \"seafolk\" == 0",
            "SameFaction == 0",
            "GetInterior == 0",
            "Random 3 < 3",
            "Player->HasItemEquipped \"tin ring\" == 0",
        ] {
            assert!(holds(&mut rpg, &sick, yes), "{yes}");
        }
        let throws: Vec<bool> = (0..64).map(|_| holds(&mut rpg, &sick, "Random 2 == 1")).collect();
        assert!(throws.contains(&true) && throws.contains(&false), "both sides come up");
        rpg.state.pc.loadout.add(id("tin ring"), 1, Attrs::new()).unwrap();
        assert!(holds(&mut rpg, &sick, "Player->HasItemEquipped \"tin ring\" == 0"), "carried is not worn");
    }

    /// A line with Morrowind's own weather condition is said in that weather and not in another: the original's filter
    /// and `world.*` read the same sky. Before the host tells of any weather the filter has no answer.
    #[test]
    fn people_greet_by_the_weather() {
        use sf_rpg::rules::{FactPath, FactValue, Outside, sym};
        use tes3::esp::{Dialogue, DialogueInfo, DialogueType2, Filter, FilterComparison, FilterType, FilterValue};
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        db.define(src, id("healer"), Npc { id: "healer".into(), name: "Healer".into(), ..Npc::default() }).unwrap();
        let dial = Dialogue { id: "Greeting 1".into(), dialogue_type: DialogueType2::Greeting, ..Dialogue::default() };
        db.define(src, id("Greeting 1"), dial.clone()).unwrap();
        let rain = Filter {
            filter_type: FilterType::Function,
            function: FilterFunction::Weather,
            comparison: FilterComparison::Equal,
            value: FilterValue::Integer(4),
            ..Filter::default()
        };
        for (n, prev, text, filters) in [("1", "", "You are dripping.", vec![rain]), ("2", "1", "Good day.", Vec::new())] {
            let mut info = DialogueInfo { id: n.into(), prev_id: prev.into(), text: text.into(), filters, ..DialogueInfo::default() };
            (info.data.speaker_rank, info.data.player_rank) = (-1, -1);
            db.define(src, mw_records::keys::info(&dial, &info), info).unwrap();
        }
        let mut rpg = Rpg::new(Arc::new(db)).unwrap();
        assert!(rpg.add_actor(HEALER, &id("healer"), ""));
        let sick = Sick(Vec::new());
        let mut greets = |weather: Option<RecordId>| {
            rpg.set_outside(Outside { weather, raining: false, night: false });
            let (talk, _) = rpg.open(HEALER, &sick).expect("the healer greets");
            talk.session.history()[0].text.clone()
        };
        let of = |name: &str| Some(mw_weather::preset_id_of(name));
        assert_eq!(greets(None), "Good day.");
        assert_eq!(greets(of("Clear")), "Good day.");
        assert_eq!(greets(of("Rain")), "You are dripping.");
        assert_eq!(greets(Some(id("a mod's own"))), "Good day.");

        rpg.set_outside(Outside { weather: of("Rain"), raining: true, night: false });
        let v = View { c: &rpg.content, s: &rpg.state, g: &rpg.script_locals, sheets: &sick };
        let raining = FactPath { head: sym::RAINING, arg: None, tail: None };
        assert_eq!(MwView::outside(&v).and_then(|o| o.fact(&raining)), Some(FactValue::Int(1)));
    }

    #[test]
    fn a_cure_leaves_the_book_and_an_unknown_spell_changes_nothing() {
        let mut rpg = game();
        let sick = Sick(vec![id("grey cough")]);
        rpg.run_console("Player->RemoveSpell \"grey cough\"\nAddSpell \"warm hands\"\nAddSpell \"no such spell\"", Some(HEALER), &sick).unwrap();
        let owner = StatOwner::Player(player_key(PlayerId::HOST).unwrap());
        assert_eq!(
            rpg.spell_orders,
            [
                SpellOrder { owner, op: EffectOp::Forget { source: id("grey cough") } },
                SpellOrder { owner: StatOwner::Actor(HEALER), op: EffectOp::Learn { source: id("warm hands") } },
            ]
        );
    }

    #[test]
    fn a_line_can_ask_for_the_players_disease() {
        let mut rpg = game();
        rpg.content.player.race = Some(id("hillfolk"));
        let ctx = ConversationCtx { player: PlayerId::HOST, speaker: HEALER, speaker_base: id("healer"), choice: None };
        let ask = |sheets: &dyn MwSheets, f| {
            let view = View { c: &rpg.content, s: &rpg.state, g: &rpg.script_locals, sheets };
            MwView::function(&view, &ctx, f)
        };
        let sick = Sick(vec![id("grey cough")]);
        assert_eq!(ask(&sick, FilterFunction::PcBlightDisease), Some(1.0));
        assert_eq!(ask(&sick, FilterFunction::PcCommonDisease), Some(0.0));
        assert_eq!(ask(&sick, FilterFunction::SameRace), Some(1.0));
        assert_eq!(ask(&Sick(vec![id("night blood")]), FilterFunction::PcVampire), Some(1.0));
        assert_eq!(ask(&Sick(vec![id("make blood")]), FilterFunction::PcVampire), Some(0.0), "known, not cast");
        assert_eq!(ask(&Sick(vec![id("slow rot")]), FilterFunction::PcCorprus), Some(1.0));
        assert_eq!(ask(&mw_rpg::NoSheets, FilterFunction::PcBlightDisease), None, "no magic in this run");
    }
}
