//! TV5 over the real install: the shipped kind file on Morrowind, Tribunal and Bloodmoon (counts from TV-R1 section 2).

use sf_records::{RecordFormat, apply_record_file};

use super::{TravelOptions, build};

#[test]
#[ignore = "needs Morrowind.esm"]
fn the_three_esms_give_the_measured_providers_and_entries() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).expect("mount").vfs;
    let mut db = mw_records::load(&vfs, &install.game_files()).expect("records").db;
    sf_travel::register_kinds(&mut db).unwrap();
    sf_travel::register_gate_kinds(&mut db).unwrap();
    super::register_kinds(&mut db).unwrap();
    let builtin = db.add_source("mw", &[]);
    let outcome = apply_record_file(&mut db, builtin, &mw_base::GAME.text("records/travel.ron"), RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);

    let b = build(&db, &TravelOptions::default());
    for line in b.report.lines() {
        eprintln!("{line}");
    }
    // Measurement: where the routes land, and exterior providers sending to an interior (priced from interior coordinates).
    let book = sf_travel::TravelBook::build(b.networks.clone()).0;
    for (id, n) in book.networks() {
        let provider_stops = n.stops.iter().filter(|s| s.board.is_some()).count();
        let to_provider = n.routes.iter().filter(|r| book.stop(&r.to).is_some_and(|s| s.board.is_some())).count();
        let cross = n
            .routes
            .iter()
            .filter(|r| {
                let from = book.stop(&r.from).and_then(|s| s.board.as_ref()).map(|l| &l.worldspace);
                r.arrive.as_ref().map(|p| &p.at.worldspace) != from
            })
            .count();
        eprintln!(
            "travel: network {id}: {provider_stops} provider stops, {} stops, {} routes, {to_provider} land on a provider stop, {cross} change worldspace",
            n.stops.len(),
            n.routes.len()
        );
    }
    for v in &b.bindings {
        eprintln!("travel: bound {} to {} at {:.1} m", v.stop.0, v.vehicle, v.distance_m);
    }

    let by = &b.report.by_kind;
    let count = |k: &str| by.get(k).map_or((0, 0), |c| (c.providers, c.entries));
    assert_eq!(count("strider"), (9, 32));
    assert_eq!(count("boat"), (15, 43));
    assert_eq!(count("gondola"), (5, 16));
    assert_eq!(count("guide"), (5, 20));
    assert_eq!(count("misc"), (3, 5));
    let providers: usize = by.values().map(|c| c.providers).sum();
    let entries: usize = by.values().map(|c| c.entries).sum();
    assert_eq!((providers, entries), (37, 116));
    assert!(b.report.unknown_cells.is_empty() && b.report.unplaced == ["wind_in_his_hair"] && b.report.unkinded.is_empty());
    for (_, n) in book.networks() {
        for s in n.stops.iter().filter(|s| !n.routes.iter().any(|r| r.from == s.key || r.to == s.key)) {
            eprintln!("travel: orphan {}", s.key.0);
        }
    }
    for (id, s) in db.iter::<tes3::esp::Script>() {
        if s.text.to_ascii_lowercase().contains("wind_in_his_hair") {
            eprintln!("travel: script {id} names wind_in_his_hair");
        }
    }
    assert_eq!(b.report.orphans, 1);
    assert_eq!(b.bindings.iter().filter(|v| v.stop.0.as_str().starts_with("mw.travel.stop:strider:")).count(), 9);
    let guide = book.networks().find(|(id, _)| id.as_str() == "mw.travel.guide").unwrap().1;
    assert!(guide.stops.iter().filter_map(|s| s.board.as_ref()).all(|l| l.worldspace != mw_world::ids::exterior()));
    assert_eq!(b.templates.len(), 37);

    // Reachable: every placed provider's record offers Travel, its stop is bound to the placed NPC, and each network has one
    // whose list holds a trip a rich player can buy.
    let (desk, _) = super::desk::TravelDesk::new(&db, &TravelOptions::default(), sf_travel::TravelParams::default());
    let party = crate::services::PartyTerms { mercantile: 30.0, luck: 40.0, personality: 40.0, fatigue_term: 1.25 };
    let gmst = mw_stats::MwGmst::from_db(&db).0;
    let call = super::desk::DeskCall {
        player: sf_rpg::PlayerId::HOST,
        now: sf_ids::GameInstant(0),
        tick: 0,
        time_scale: 30.0,
        followers: super::desk::Followers::default(),
        terms: crate::services::BarterTerms { merchant_is_creature: false, disposition: 50, pc: party, npc: party },
        gmst: &gmst,
        follower_pricing: crate::services::FollowerPricing::OpenMw,
        facts: &super::tests::Facts { gold: 10_000, hunted: false },
    };
    for (id, n) in desk.book.networks() {
        let sale = n.stops.iter().find_map(|s| {
            let actor = s.operator.as_ref()?.actor?;
            assert_eq!(desk.stop_of(actor), Some(&s.key));
            let rows = desk.entries(actor, &call);
            let row = rows.into_iter().find(|r| r.state == sf_rpg::service::EntryState::Available)?;
            let to = sf_travel::StopKey(row.id.0.clone());
            Some(format!("{} to {} for {} ({:?})", s.key.0, desk.place_name(&s.key, &to), row.price, row.detail))
        });
        eprintln!("travel: buyable {id}: {}", sale.unwrap_or_else(|| panic!("{id}: nothing to buy")));
    }

    // Measurement: who stands where, what each trip costs, and who of another kind stands near its arrival (the owner's scene).
    let boards: Vec<_> = desk.book.networks().flat_map(|(id, n)| n.stops.iter().filter_map(move |s| Some((id, s, s.board.as_ref()?)))).collect();
    for (id, s, b) in &boards {
        let Some(actor) = s.operator.as_ref().and_then(|o| o.actor) else { continue };
        eprintln!("travel: at {} {} {:.1?}", s.key.0, b.worldspace.as_str(), b.pos.to_f64().to_array());
        for q in desk.quotes(actor, &call) {
            let Some(l) = desk.book.landing(q.route) else { continue };
            let near = boards.iter().filter(|(other, _, at)| other != id && at.worldspace == l.at.worldspace);
            let near = near.map(|(_, o, at)| (at.pos.delta_f32(l.at.pos).length(), &o.key.0)).min_by(|a, b| a.0.total_cmp(&b.0));
            let at = l.at.pos.to_f64();
            eprintln!("travel:   {} at {at:.1} for {} gold, next {near:.0?}", desk.place_name(&q.from, &q.to), q.cost.gold);
        }
    }
}
