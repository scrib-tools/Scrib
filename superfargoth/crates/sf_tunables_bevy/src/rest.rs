//! Systems with nothing to do rest: one switch over the run conditions that only save the start of a system.
//!
//! Such a condition says "there is work" and changes nothing a player sees: with it the system starts when a message came or a
//! list filled, without it the system starts every time and returns at once. [`when`] puts it behind [`REST`], so one running
//! game measures both arms (`ab app.idle.rest true,false`).
//!
//! What the condition owes its system: it is true whenever the system would do anything, and it reads its messages on every
//! look (`on_message` does), or an old one starts the system late.

use bevy_ecs::prelude::*;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};

pub const REST: Def<bool> = def!(bool "app.idle.rest" = true)
    .help("Systems that have nothing to do are not started; off: they start every time and return at once. Looks and plays the same, only the cost differs")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The switch over all resting systems.
pub const TUNABLES: &[&dyn AnyDef] = &[&REST];

/// The live value of [`REST`]. Without it systems rest.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdleRest(pub bool);

impl Default for IdleRest {
    fn default() -> Self {
        Self(REST.default_value())
    }
}

/// Run condition: `due`, or nothing may rest ([`REST`] is off). `due` is asked every time, also then.
pub fn when<M, C: SystemCondition<M>>(due: C) -> impl SystemCondition<()> {
    IntoSystem::into_system(due.or_eager(nothing_rests))
}

fn nothing_rests(rest: Option<Res<IdleRest>>) -> bool {
    rest.is_some_and(|r| !r.0)
}

#[cfg(test)]
mod tests {
    use bevy_app::{App, Update};
    use bevy_ecs::prelude::*;
    use bevy_ecs::schedule::common_conditions::on_message;

    use super::{IdleRest, REST, when};
    use crate::{SetBy, SetTunable, TunablesAppExt, TunablesPlugin};

    #[derive(Message)]
    struct Asked;

    #[derive(Resource, Default)]
    struct Ran(u32);

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).add_message::<Asked>().init_resource::<Ran>().init_resource::<IdleRest>();
        let _bound = app.add_tunable(&REST).bind_resource(|s: &mut IdleRest, v| s.0 = v);
        app.add_systems(Update, (|mut ran: ResMut<Ran>| ran.0 += 1).run_if(when(on_message::<Asked>)));
        app
    }

    fn ran_in(app: &mut App, frames: u32) -> u32 {
        app.world_mut().resource_mut::<Ran>().0 = 0;
        (0..frames).for_each(|_| app.update());
        app.world().resource::<Ran>().0
    }

    #[test]
    fn a_system_with_nothing_to_do_rests_until_it_is_asked() {
        let mut app = app();
        assert_eq!(ran_in(&mut app, 10), 0);
        app.world_mut().write_message(Asked);
        assert_eq!(ran_in(&mut app, 10), 1, "in the frame of the message, and only then");
    }

    #[test]
    fn the_switch_starts_every_system_again() {
        let mut app = app();
        app.world_mut().write_message(SetTunable::new("app.idle.rest", "false", SetBy::Console));
        assert_eq!(ran_in(&mut app, 10), 10);
        app.world_mut().write_message(SetTunable::new("app.idle.rest", "true", SetBy::Console));
        assert_eq!(ran_in(&mut app, 10), 0);
    }
}
