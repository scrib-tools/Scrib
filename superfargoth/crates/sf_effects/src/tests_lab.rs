//! What the magic tests stand on (magic.md "Tests"): the made-up stats `life` and `power`, and characters with a sheet, an
//! active set, a book and tags of their own.

use std::collections::BTreeMap;

use sf_records::RecordId;
use sf_stats::{
    ActorKey, ApplyCtx, Inputs, Rebase, Role, Rules, Settle, Sheet, StatDef, StatIdx, StatKind, StatOp, StatOwner, StatTable,
    TestModel,
};

use crate::{
    ActiveSet, ActorRef, Body, CastClock, CastEnv, CastInput, CastStep, CastSteps, EffectCtx, EffectEnv, EffectEvent, EffectIdAlloc, EffectOp, EffectOut, EffectRequest,
    EffectRules, EffectTable, GameMinutes, Released, RollSeed, SourceTable, SpellBook, Tag, TriggerClock, TriggerEnv, TriggerFact,
    TriggerLimits, apply_book, cast_failed, every, fire, refusal, release_op,
    run_cast, tick,
};

pub(crate) const LIFE: StatIdx = StatIdx(0);
pub(crate) const POWER: StatIdx = StatIdx(1);
pub(crate) const ME: ActorRef = StatOwner::Actor(ActorKey(1));
pub(crate) const FOE: ActorRef = StatOwner::Actor(ActorKey(2));
/// Sixty ticks a second.
pub(crate) const DT: f32 = 1.0 / 60.0;

/// `life` and `power` (the `Mana` role), both pools.
pub(crate) fn stats() -> StatTable {
    let pool = |key: &str| StatDef {
        key: key.into(),
        kind: StatKind::Pool { depleted_below: 0.0, rebase: Rebase::KeepCurrent },
        group: "pool".into(),
        public: false,
        label: format!("stat.{key}"),
    };
    StatTable::new(vec![pool("life"), pool("power")], &[(Role::Health, "life".into()), (Role::Mana, "power".into())]).unwrap()
}

/// One character.
pub(crate) struct Being {
    pub sheet: Sheet,
    pub set: ActiveSet,
    pub book: SpellBook,
    pub tags: Vec<Tag>,
}

/// Two characters, 100 life and 100 power each, and the tables.
pub(crate) struct Lab {
    pub stats: StatTable,
    pub defs: EffectTable,
    pub sources: SourceTable,
    pub rules: EffectRules,
    sheet_rules: Rules,
    pub beings: BTreeMap<ActorRef, Being>,
    pub tick: u32,
    ids: EffectIdAlloc,
    pub events: Vec<EffectEvent>,
    pub requests: Vec<EffectRequest>,
    /// What each is casting.
    pub casts: BTreeMap<ActorRef, Option<CastClock>>,
    pub limits: TriggerLimits,
    clocks: BTreeMap<ActorRef, TriggerClock>,
    /// What happened since the triggers were last asked.
    pub facts: Vec<TriggerFact>,
    /// For the start of the next [`Lab::turn`].
    pub queue: Vec<(ActorRef, EffectOp)>,
    pub dropped: usize,
}

impl Lab {
    pub(crate) fn new(defs: EffectTable, sources: SourceTable) -> Self {
        let (stats, sheet_rules) = (stats(), TestModel::default().rules());
        let being = |owner| {
            let mut sheet = Sheet::new(&stats);
            let full = [LIFE, POWER].map(|stat| StatOp::SetBase { stat, value: 100.0 });
            let inputs = Inputs::default();
            let cause = sf_stats::Cause { kind: sf_stats::CauseKind::Debug, source: None, tick: 0 };
            let ctx = ApplyCtx { owner, cause, inputs: &inputs };
            assert_eq!(sf_stats::apply(&stats, &sheet_rules, &mut sheet, &full, &ctx, &mut Vec::new()), 0);
            sheet.settle(&stats, &sheet_rules, &inputs, Settle::NewCharacter);
            (owner, Being { sheet, set: ActiveSet::new(), book: SpellBook::new(), tags: Vec::new() })
        };
        let beings = [ME, FOE].map(being).into();
        Self {
            stats,
            defs,
            sources,
            rules: EffectRules::standard(),
            sheet_rules,
            beings,
            tick: 0,
            ids: EffectIdAlloc::default(),
            events: Vec::new(),
            requests: Vec::new(),
            casts: [ME, FOE].map(|who| (who, None)).into(),
            limits: TriggerLimits::default(),
            clocks: [ME, FOE].map(|who| (who, TriggerClock::default())).into(),
            facts: Vec::new(),
            queue: Vec::new(),
            dropped: 0,
        }
    }

    pub(crate) fn now(&self, who: ActorRef, stat: StatIdx) -> f32 {
        self.beings[&who].sheet.view(&self.stats).current(stat)
    }

    /// Takes `amount` off `who`'s life.
    pub(crate) fn hurt(&mut self, who: ActorRef, amount: f32) {
        let op = StatOp::PoolAdjust { pool: LIFE, delta: -amount, below_zero: false, above_max: false };
        let cause = sf_stats::Cause { kind: sf_stats::CauseKind::Debug, source: None, tick: self.tick };
        self.take(EffectOut { stat_ops: vec![(who, op, cause)], ..EffectOut::default() });
    }

    /// `ops` on `who`, as the host runs them.
    pub(crate) fn run(&mut self, who: ActorRef, ops: &[EffectOp]) {
        let being = self.beings.get_mut(&who).unwrap();
        let (mut set, mut book) = (std::mem::take(&mut being.set), std::mem::take(&mut being.book));
        let mut out = EffectOut::default();
        {
            let me = &self.beings[&who];
            let others = |other| {
                let b: &Being = self.beings.get(&other)?;
                Some(Body { sheet: Some(b.sheet.view(&self.stats)), tags: &b.tags, active: &b.set })
            };
            let sheet = me.sheet.view(&self.stats);
            let env = EffectEnv {
                tags: &me.tags,
                others: &others,
                ..EffectEnv::new(&self.defs, &self.stats, &self.sources, &self.rules, Some(sheet), GameMinutes::default())
            };
            let mut ctx = EffectCtx { target: who, tick: self.tick, dt: DT, ids: &mut self.ids };
            apply_book(&env, &mut set, &mut book, ops, &mut ctx, &mut out);
        }
        let being = self.beings.get_mut(&who).unwrap();
        (being.set, being.book) = (set, book);
        self.take(out);
    }

    fn take(&mut self, out: EffectOut) {
        let inputs = Inputs::default();
        for (owner, op, cause) in &out.stat_ops {
            let sheet = &mut self.beings.get_mut(owner).unwrap().sheet;
            let ctx = ApplyCtx { owner: *owner, cause: *cause, inputs: &inputs };
            sf_stats::apply(&self.stats, &self.sheet_rules, sheet, std::slice::from_ref(op), &ctx, &mut Vec::new());
        }
        self.events.extend(out.events);
        self.requests.extend(out.requests);
        self.facts.extend(out.facts);
    }

    /// The whole tick as the host runs it: what waits, the triggers, the end of the tick; what touches or flies at
    /// somebody lands on the next.
    pub(crate) fn turn(&mut self) {
        for (who, op) in std::mem::take(&mut self.queue) {
            self.run(who, &[op]);
        }
        self.ask_triggers();
        self.step();
        for request in std::mem::take(&mut self.requests) {
            match request {
                EffectRequest::Touch { target, delivery } => self.queue.push((target, delivery.inflict())),
                EffectRequest::Launch(d) => self.queue.extend(d.aim.map(|aim| (aim, d.inflict()))),
                EffectRequest::Effect { .. } => {}
            }
        }
    }

    /// This tick of `who`'s cast, and what it releases at the other; the steps.
    pub(crate) fn cast(&mut self, who: ActorRef, input: &[CastInput]) -> Vec<CastStep> {
        let mut clock = self.casts.get_mut(&who).unwrap().take();
        let steps: CastSteps = {
            let me = &self.beings[&who];
            let sheet = me.sheet.view(&self.stats);
            let env = EffectEnv {
                tags: &me.tags,
                ..EffectEnv::new(&self.defs, &self.stats, &self.sources, &self.rules, Some(sheet), GameMinutes::default())
            };
            let refusal = |source: &RecordId, pulse| refusal(&env, &me.set, &me.book, source, pulse, self.tick);
            let silenced = me.set.has_tag(&self.defs, &Tag::new(crate::SILENCED));
            run_cast(&mut clock, input, &CastEnv { sources: &self.sources, refusal: &refusal, silenced, tick: self.tick, dt: DT })
        };
        let mut out: Vec<CastStep> = steps.iter().map(|(_, step)| *step).collect();
        let before = self.events.len();
        for (source, step) in steps {
            if let CastStep::Release { pulse } = step {
                self.run(who, &[release_op(who, source, pulse, Some(if who == ME { FOE } else { ME }), self.tick)]);
            }
        }
        for event in &self.events[before..] {
            if let EffectEvent::CastFailed { source, reason, .. } = event {
                out.extend(cast_failed(&mut clock, source, *reason).map(|(_, step)| step));
            }
        }
        self.casts.insert(who, clock);
        out
    }

    pub(crate) fn ask_triggers(&mut self) {
        let mut out = Released::default();
        let mut clocks = std::mem::take(&mut self.clocks);
        {
            let bodies = |who| {
                let b: &Being = self.beings.get(&who)?;
                Some(Body { sheet: Some(b.sheet.view(&self.stats)), tags: &b.tags, active: &b.set })
            };
            let (defs, sources, limits, tick) = (&self.defs, &self.sources, self.limits, self.tick);
            let env = TriggerEnv { defs, sources, bodies: &bodies, limits, tick, dt: DT };
            for fact in &self.facts {
                fire(&env, fact, clocks.get_mut(&fact.carrier).unwrap(), &mut out);
            }
            for (who, clock) in &mut clocks {
                every(&env, *who, clock, &mut out);
            }
        }
        self.clocks = clocks;
        self.facts.clear();
        self.queue.extend(out.ops);
        self.dropped += out.dropped;
    }

    /// On which ticks `effect` landed on `who`.
    pub(crate) fn landed(&self, who: ActorRef, effect: &str) -> Vec<u32> {
        self.events
            .iter()
            .filter_map(|e| match e {
                EffectEvent::Applied { target, effect: e, tick, .. } if *target == who && e.as_str() == effect => Some(*tick),
                _ => None,
            })
            .collect()
    }

    /// The end of the tick: what runs ages on everybody.
    pub(crate) fn step(&mut self) {
        let mut out = EffectOut::default();
        for (who, being) in &mut self.beings {
            let ctx = EffectCtx { target: *who, tick: self.tick, dt: DT, ids: &mut self.ids };
            tick(&self.defs, &self.stats, &mut being.set, &ctx, &mut out);
        }
        self.take(out);
        self.tick += 1;
    }
}

/// `id` lands on whoever runs it, from `caster`, with all its entries.
pub(crate) fn inflict(sources: &SourceTable, id: &str, caster: ActorRef) -> EffectOp {
    let def = sources.get(&RecordId::new(id)).unwrap();
    EffectOp::Inflict {
        source: def.source_ref(),
        class: def.class,
        caster: Some(caster),
        entries: def.effects.clone(),
        flags: crate::InstanceFlags::default(),
        rolls: RollSeed(7),
    }
}
