//! A witness says what it saw (`docs/specs/crime.md` "Reactions, arrest, jail"): each witness of an [`OffenceAssessed`]
//! whose response names a bark concept ([`sf_crime::Response::say`], the game's rules pick it) sends one [`BarkCue`] at
//! `Reaction`, with the offence as `event.offence`. `sf_rpg::barks` finds the line and keeps a crowd from shouting it at
//! once (dedupe, gaps, caps), so nothing is capped here.
//!
//! Off with `crime.witness.enabled`.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use sf_ai_bevy::barks::{BarkCue, BarkUrgency};
use sf_rpg::rules::{DialogueTick, FactValue, event};

use crate::host::CrimeHostSystems;
use crate::pursuit::witnesses_on;
use crate::reports::OffenceAssessed;

pub(crate) fn add(app: &mut App) {
    app.add_message::<BarkCue>()
        .add_systems(FixedUpdate, say_reactions.in_set(crate::rest::ReportStage).after(CrimeHostSystems::Assess).before(CrimeHostSystems::Reports).run_if(witnesses_on));
}

/// This tick's assessed offences → cues (module docs). Without a dialogue host the cues carry tick 0.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn say_reactions(mut assessed: MessageReader<OffenceAssessed>, tick: Option<Res<DialogueTick>>, mut cues: MessageWriter<BarkCue>) {
    let now = tick.as_deref().copied().unwrap_or_default();
    for OffenceAssessed { attempt, assessment } in assessed.read() {
        for w in &assessment.per_witness {
            if let Some(say) = &w.response.say {
                let cue = BarkCue::new(w.witness, say.clone(), BarkUrgency::Reaction, now);
                cues.write(cue.with(event::OFFENCE, FactValue::Id(attempt.kind.clone())));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use sf_crime::{Response, WitnessReaction};
    use sf_ids::ActorKey;
    use sf_records::RecordId;
    use sf_tunables_bevy::{SetBy, SetTunable};

    use super::*;
    use crate::OffenceAttempted;
    use crate::tests_reports::{GUARD, PASSER, app, steal_by, tick};

    /// Every cue sent, in order.
    #[derive(Resource, Default)]
    struct Cues(Vec<BarkCue>);

    /// The passer-by calls "bark.zorp", the guard says nothing: what a game's rules could answer.
    fn words(mut attempted: MessageReader<OffenceAttempted>, mut out: MessageWriter<OffenceAssessed>) {
        for OffenceAttempted(attempt) in attempted.read() {
            let answer = |witness: ActorKey, say: Option<&str>| WitnessReaction { witness, response: Response { say: say.map(RecordId::new), ..Response::default() } };
            let assessment = sf_crime::Assessment {
                jurisdiction: crate::tests_reports::jur("a"),
                seen: true,
                per_witness: vec![answer(GUARD, None), answer(PASSER, Some("bark.zorp"))],
                reports: sf_crime::ReportPlan::default(),
            };
            out.write(OffenceAssessed { attempt: attempt.clone(), assessment });
        }
    }

    fn theatre() -> App {
        // Nobody for the stub's own assess to see, so only `words` answers.
        let mut app = app(Vec::new());
        app.init_resource::<Cues>().insert_resource(DialogueTick(7)).add_systems(FixedUpdate, words.in_set(CrimeHostSystems::Assess)).add_systems(
            FixedUpdate,
            (|mut cues: MessageReader<BarkCue>, mut all: ResMut<Cues>| all.0.extend(cues.read().cloned())).after(CrimeHostSystems::Tags),
        );
        app
    }

    #[test]
    fn a_witness_with_words_cues_them_once_and_a_silent_one_does_not() {
        let mut app = theatre();
        steal_by(&mut app, &[sf_ids::PlayerId::HOST], "a");
        (0..5).for_each(|_| tick(&mut app));
        let want = BarkCue::new(PASSER, "bark.zorp", BarkUrgency::Reaction, DialogueTick(7)).with(event::OFFENCE, FactValue::Id(RecordId::new("theft")));
        assert_eq!(app.world().resource::<Cues>().0, [want]);
    }

    #[test]
    fn nobody_speaks_with_witnesses_switched_off() {
        let mut app = theatre();
        app.world_mut().write_message(SetTunable::new("crime.witness.enabled", "false", SetBy::Console));
        app.update();
        steal_by(&mut app, &[sf_ids::PlayerId::HOST], "a");
        (0..5).for_each(|_| tick(&mut app));
        assert!(app.world().resource::<Cues>().0.is_empty());
    }
}
