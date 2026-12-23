//! The arrangements of the HUD as the choices of the options screen ([`HUD_LAYOUTS`], the row `ui.hud.layout`); what is
//! picked is followed in `sf_ui_bevy::hud_layout`.

use bevy_ecs::prelude::*;
use bevy_log::warn;
use sf_ui::{HUD_LAYOUT_ACTIVE, HUD_LAYOUTS, SettingOption, SettingValue};
use sf_ui_bevy::{HudLayout, UiLocalizer, UiSettingsStore};

use crate::theme::{missing, name};

/// The records' layouts, by their labels; a stored id that is none of them stays one, last. The default is the row's own
/// option, as it needs no record.
pub(crate) fn offer_layouts(layout: Res<HudLayout>, localizer: Option<Res<UiLocalizer>>, store: Option<ResMut<UiSettingsStore>>) {
    let Some(mut store) = store else { return };
    if !layout.is_changed() && !store.is_changed() && !localizer.as_ref().is_some_and(DetectChanges::is_changed) {
        return;
    }
    // No records loaded yet: nothing is known to be missing.
    if layout.parts().is_empty() {
        return;
    }
    let words = localizer.as_ref().map(|l| &l.0);
    let default = HUD_LAYOUT_ACTIVE.default_value();
    let records = layout.layouts().iter().filter(|(id, _)| *id != default);
    let mut layouts: Vec<_> = records
        .map(|(id, def)| SettingOption { id: id.clone(), label: name(if def.label.is_empty() { id } else { &def.label }, words) })
        .collect();
    if let Some(SettingValue::Text(stored)) = store.0.get(HUD_LAYOUT_ACTIVE.name())
        && stored != default
        && !layout.layouts().contains_key(stored)
    {
        layouts.push(SettingOption { id: stored.clone(), label: missing(stored, "hud-layout-not-installed", words) });
    }
    if store.0.offered(HUD_LAYOUTS).unwrap_or_default() != layouts {
        for issue in store.0.offer_options(HUD_LAYOUTS, layouts) {
            warn!("HUD layouts: {issue}");
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy_app::{App, Update};
    use sf_records::{RecordDb, RecordFormat, apply_record_file};
    use sf_ui::{SettingsStore, UiRegistry};

    use super::*;

    const PART: &str = r#"define(kind: "ui.hud_part", id: "hud.tide", value: ()),"#;

    fn records(rows: &str) -> RecordDb {
        let mut db = RecordDb::new();
        sf_ui::register_kinds(&mut db).unwrap();
        let source = db.add_source("harbour", &[]);
        let outcome = apply_record_file(&mut db, source, &format!("[{rows}]"), RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        db
    }

    #[test]
    fn the_records_layouts_are_offered_and_a_gone_one_stays_chosen() {
        let row = r#"define(kind: "ui.setting", id: "ui.hud.layout", value: (label: "l", kind: Choice(default: "default", options: ["default"], options_from: "hud.layouts"))),"#;
        let mut store = SettingsStore::new(&UiRegistry::build(&records(row)).0);
        store.set("ui.hud.layout", SettingValue::Text("quiet_harbour".into())).unwrap();
        let mut app = App::new();
        app.init_resource::<HudLayout>().insert_resource(UiSettingsStore(store)).add_systems(Update, offer_layouts);
        let mut offered = |rows: Option<&str>| {
            if let Some(rows) = rows {
                app.world_mut().resource_mut::<HudLayout>().set_records(&records(&format!("{PART}{rows}")));
            }
            app.update();
            let store = &app.world().resource::<UiSettingsStore>().0;
            assert_eq!(store.get("ui.hud.layout"), Some(&SettingValue::Text("quiet_harbour".into())), "the pick stays");
            store.offered(HUD_LAYOUTS).unwrap_or_default().iter().map(|o| format!("{}: {}", o.id, o.label)).collect::<Vec<_>>()
        };
        assert!(offered(None).is_empty(), "no records yet");
        let mods = r#"define(kind: "ui.hud_layout", id: "quiet_harbour", value: (label: "At the quay")), define(kind: "ui.hud_layout", id: "low_tide", value: ()),
            define(kind: "ui.hud_layout", id: "default", value: ()),"#;
        assert_eq!(offered(Some(mods)), ["low_tide: Low tide", "quiet_harbour: At the quay"]);
        assert_eq!(offered(Some("")), ["quiet_harbour: quiet_harbour (not installed)"]);
        assert_eq!(offered(Some(mods)), ["low_tide: Low tide", "quiet_harbour: At the quay"]);
    }
}
