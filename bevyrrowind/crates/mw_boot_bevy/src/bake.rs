//! `bevyrrowind bake`: cooks every model the records reference, indexes the
//! exterior's placements, bakes its terrain (specs:
//! `superfargoth/docs/specs/bake.md`, `streaming.md`, `terrain.md`), and
//! saves the profile manifest the viewer and streaming load from.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use mw_bake::{BakeSummary, VfsInputs, world};
use mw_install::MorrowindInstall;
use mw_world::MwTerrainSource;
use sf_bake::{CHAINS_AT_ONCE, Chain, Store};
use sf_ui::progress::{LOOK_STAGE, Progress};

use crate::Result;
use crate::parts::{Telling, each};
use crate::prepare::{Gate, Stopped, counting, side_by_side};

/// The cache root: `--cache`, else the platform's local data dir.
pub fn cache_root(explicit: Option<PathBuf>) -> Result<PathBuf> {
    explicit.or_else(mw_bake::default_cache_root).ok_or_else(|| "no local data directory; pass --cache".into())
}

/// `tunables`: the run's store, for what the bake reads from it (`ai.nav.link.*`, `ai.nav.route.*`). `full`: look at every
/// product even when nothing changed since the last finished bake ([`mw_bake::finish`]). `ground`: the ground texture arrays the
/// game will load, told once the content's records are there ([`world::ground_cap`]). `progress`: told each phase, and asked on the
/// way whether to stop (`prepare.rs`; [`Stopped`]), and told when the work of each part ran and what failed of it (`parts.rs`).
#[allow(clippy::too_many_lines)]
pub fn run(
    install: &MorrowindInstall,
    cache: Option<PathBuf>,
    tunables: &sf_tunables::Tunables,
    full: bool,
    ground: impl FnOnce(&sf_records::RecordDb) -> sf_terrain::LayerCap,
    progress: &Progress,
) -> Result {
    let started = Instant::now();
    progress.begin("content", 0);
    let root = cache_root(cache)?;
    let crate::mods::ProfileContent { vfs, content, fingerprint, textures, unread } = crate::mods::load_content(install, false)?;
    let loaded = started.elapsed();
    let ground = ground(&content.db);
    let store = Store::open(&root)?;
    let profile = mw_bake::profile_name(install);
    // The user's animation libraries (animation-sources.md): optional, BYO. The slot manifest comes
    // through the VFS (MQ21: a mod or loose `animation/sources.ron` replaces the shipped one). A
    // missing library folder the last bake used fails here, before anything is written (BG-178).
    let anim_sources = mw_bake::sources::AnimSources::local_from_vfs(&vfs)?;
    anim_sources.check_folder(&store.load_manifest(&profile)?)?;
    // Before anything asks whether the last bake still stands: from here on it does not.
    let unread = [unread, look_over(&store, &profile, progress)?].concat();
    let stamp = mw_bake::finish::executable().and_then(|exe| mw_bake::finish::stamp(install, sf_bake::Digest(fingerprint), exe, tunables, ground, &anim_sources));
    let mut finishing = mw_bake::finish::Finishing::new(&store, &profile, stamp);
    // Content the bake goes without this time: the next one looks again.
    finishing.left.passing.extend(unread);
    // The ragdoll table is printed by a full look only.
    let full = full || std::env::var_os("BEVYRROWIND_RAGDOLL_REPORT").is_some();
    if let Some(said) = finishing.nothing_to_do(full, || started.elapsed())? {
        progress.end();
        println!("{said}");
        return Ok(());
    }
    let mut models = mw_bake::referenced_models(&content.db);
    // Mesh fields no importer handles (vanilla has "Add World Art").
    let importers = mw_bake::importers();
    let unsupported: Vec<String> = models.keys().filter(|p| importers.for_path(p).is_none()).cloned().collect();
    models.retain(|p, _| importers.for_path(p).is_some());
    if !unsupported.is_empty() {
        println!("ignoring {} model paths without an importer: {}", unsupported.len(), unsupported.join(", "));
    }
    let paths: Vec<String> = models.keys().cloned().collect();

    println!("baking {} models and the exterior for profile {profile} into {}", paths.len(), root.display());
    // Texture sources (textures-adapter.md §8): which VFS sources read with a non-default profile.
    for (source, pack) in textures.assigned() {
        println!("texture profile: {} -> {}", vfs.source(source).label(), pack.name);
    }
    for warning in &textures.warnings {
        println!("texture profile warning: {warning}");
    }
    let prepare = Instant::now();
    let db = Arc::new(content.db);
    let vfs = Arc::new(vfs);
    let terrain = Arc::new(MwTerrainSource::new(db.clone()));
    let layers = Arc::new(world::MwLayers::with_sources(&db, &vfs, &textures));
    let (layer_normals, layer_arms) = layers.companion_counts();
    let layer_count = layers.len();
    let extra: Vec<_> = world::source_tile_fingerprints(&terrain).into_iter().chain(layers.fingerprints()).collect();
    let anim_sources = Arc::new(anim_sources);
    let inputs = Arc::new(
        VfsInputs::new(vfs.clone(), install, root.join("filehash.memo"))
            .with_anim_sources(anim_sources.clone())
            .with_records(db.clone())
            .with_extra_records(extra),
    );
    let prepared = prepare.elapsed();

    // A stop: what is made stays and is found by the next bake; neither the finish nor, before the start point, the manifest is written.
    let leave = |stopped: Stopped| -> Box<dyn std::error::Error> {
        match inputs.save() {
            Ok(()) => stopped.into(),
            Err(e) => e.into(),
        }
    };
    // Each phase asks first. `stops`: also on the way (`Gate`), only for the models, whose steps hand on every error: some steps of the
    // chains go on without a product and would keep the result.
    let gate = Arc::new(Gate::new(inputs.clone(), progress.clone()));
    let phase = |id: &str, total: usize, stops: bool| -> Result {
        gate.shut(false);
        if progress.stopped() {
            return Err(leave(Stopped));
        }
        gate.shut(stops);
        progress.begin(id, total as u64);
        Ok(())
    };
    // A mod's `.glb` over a `.nif` of the same path (textures-adapter.md does the same for pictures).
    let swaps = mw_bake::model_swaps(&vfs, &db);
    let importers = importers.with_swaps(swaps.clone());
    let baker = mw_bake::model_baker_with(store.clone(), gate.clone(), &importers);
    // Meshes + LODs, and each model's static collision source (bake-adapter.md).
    let mut keys = mw_bake::model_keys(&paths);
    keys.extend(mw_bake::collision::collision_keys(&paths));
    phase("models", keys.len(), true)?;
    let report = counting(&baker, &keys, progress, || baker.bake(&keys));
    let tell = Telling { progress, baker: &baker };
    // What the summary at the end counts as failed: a model that is not there at all is none.
    let unmade = |gone: bool| report.failures().filter(move |(k, e)| k.step == sf_model::steps::MeshCookStep::ID && mw_bake::is_missing(e) == gone);
    let subjects = |gone: bool| unmade(gone).map(|(k, _)| k.subject.as_str()).collect::<HashSet<_>>();
    let (missing, broken) = (subjects(true), subjects(false));
    tell.failed("models", unmade(false));
    if !swaps.is_empty() {
        let (replaced, kept) = mw_bake::swapped_models(&store, &baker.manifest(), &swaps, &paths);
        println!("{} models replaced by a mod's", replaced.len());
        if !kept.is_empty() {
            println!("{} models a mod replaces keep their own shape, because they move: {}", kept.len(), kept.join(", "));
        }
    }
    let nav_setup = mw_bake::nav::NavSetup::new(&vfs, tunables)?;
    let at_once = tunables.id_of(&CHAINS_AT_ONCE).map_or(CHAINS_AT_ONCE.default_value(), |id| tunables.read(id)) as usize;
    let ext = [world::exterior()];
    // Chains side by side (bake.md "Execution"), each after those it names, on its own handle of the one baker; listed in the
    // order one after another takes. What a chain hands on lies in a cell of its own; nothing is printed before all ended. A stop
    // leaves cells empty: `side_by_side` gives its error then, before any is read.
    phase("places", 0, false)?;
    let (exterior, nav, interact, lamps, actors) = (OnceLock::new(), OnceLock::new(), OnceLock::new(), OnceLock::new(), OnceLock::new());
    let (items, scripts, images, still, catalog) = (OnceLock::new(), OnceLock::new(), OnceLock::new(), OnceLock::new(), OnceLock::new());
    let before = side_by_side(progress, at_once, vec![
        Chain::new("ground", &[], || {
            tell.during("ground", || {
                let made = world::bake_exterior(&mut baker.clone(), &db, terrain, layers, &paths, ground);
                tell.failed("ground", each(&made.failures));
                if let Some(line) = lost_links(&made) {
                    progress.failed("ground", line);
                }
                let _ = exterior.set(made);
            });
        }),
        // Navmeshes (nav.md "Bake"): after the terrain, which the tiles read (and the collision cook above).
        Chain::new("nav", &["ground"], || {
            tell.during("nav", || {
                let made = mw_bake::nav::bake_nav(&mut baker.clone(), &db, &paths, nav_setup);
                tell.failed("nav", each(&made.failures));
                let _ = nav.set(made);
            });
        }),
        Chain::new("actors", &[], || {
            let mut baker = baker.clone();
            // Furniture interactable defs (interaction-adapter.md "Defs from the census"): census models measured.
            tell.during("furniture", || {
                let made = mw_bake::interact::bake_interact(&mut baker, &db);
                tell.failed("furniture", each(&made.failures));
                let _ = interact.set(made);
            });
            // Lamp emitters (local-shadows.md 3.7, BG-119): where each lamp model lights from, its enclosure.
            tell.during("lamps", || {
                let made = mw_bake::lamps::bake_lamp_emitters(&mut baker, &db);
                tell.failed("lamps", each(&made.failures));
                let _ = lamps.set(made);
            });
            if progress.stopped() {
                return;
            }
            // Animation (bake-adapter.md "Animation"): skeletons, clips and graphs of every actor.
            tell.during("actors", || {
                let made = bake_actors(&mut baker, &db, &vfs, &anim_sources);
                tell.failed("actors", each(&made.anim.failures));
                tell.failed("actors", each(&made.rig_failures));
                tell.lines(sf_ragdoll::steps::RAGDOLL_COOK, made.ragdolls.failed.iter().map(|(s, e)| (s.as_str(), e)));
                let _ = actors.set(made);
            });
        }),
        // Item bodies and the settle test of placed items (physics-adapter.md "Items"): on the index's pages and the terrain.
        Chain::new("items", &["ground"], || {
            tell.during("items", || {
                let bodies = mw_bake::body::bake_bodies(&baker, &db, &paths);
                let modelled = bodies.failed.iter().filter(|(path, _)| !missing.contains(path.as_str()));
                tell.lines(mw_bake::body::BODY_COOK, modelled.map(|(path, e)| (path.as_str(), e)));
                let checked = mw_bake::body::check_items(&mut baker.clone(), &db);
                tell.lines(mw_bake::body::ITEMS_CHECK, checked.failed.iter().map(|(page, e)| (page.as_str(), e)));
                let _ = items.set((bodies, checked));
            });
        }),
        // Legacy scripts (scripting-adapter.md, M5 W2): MWScript -> Luau modules + bytecode, coverage report.
        Chain::new("scripts", &[], || {
            tell.during("scripts", || {
                let made = mw_bake::script::bake_scripts(&mut baker.clone(), &store, &db);
                tell.lines("scripts", made.failures.iter().chain(&made.report.compile_errors).map(|line| ("", line)));
                let _ = scripts.set(made);
            });
        }),
        // After the ground for the memory alone: the layer arrays and 4096² textures would not fit beside each other.
        Chain::new("textures", &["ground"], || {
            let mut baker = baker.clone();
            tell.during("textures", || {
                // Albedo de-lighting (bake.md "De-lighting"): roles per model, de-lit BC7 KTX2 per texture, the layer's index.
                let delight = mw_bake::delight::bake_delight(&mut baker, &importers, &vfs, &paths, mw_bake::delight::DEFAULT_STRENGTH, &textures);
                tell.failed("textures", each(&delight.failures).filter(|(k, _)| k.step != mw_bake::delight::ROLES_STEP));
                if progress.stopped() {
                    return;
                }
                // Texture cook (textures.md §5): every other referenced texture as BCn KTX2, after de-light (it skips de-lit ones).
                let cook = mw_bake::cook::bake_cook(&mut baker, &vfs, &delight, &textures);
                tell.failed("textures", each(&cook.failures));
                let _ = images.set((delight, cook));
            });
        }),
        // Static scene (static-scene.md, scene-runtime-plan.md §3.3): one `scene.cells` table per
        // exterior cell, then the geometry of every chain they name. After the terrain (each cell's
        // land minimum) and the de-light (per-texture alpha classes): `bake_scene` refuses otherwise.
        Chain::new("scene", &["ground", "textures"], || {
            let mut baker = baker.clone();
            tell.during("scene", || {
                let scene = mw_bake::scene::bake_scene(&mut baker, &db, &ext);
                match &scene {
                    Ok(cells) => tell.failed("scene", cells.failures()),
                    Err(e) => tell.lines("scene", [("", e)]),
                }
                if progress.stopped() {
                    return;
                }
                let chains = scene.as_ref().ok().map(|_| mw_bake::scene::bake_chains(&baker, &ext));
                tell.failed("scene", chains.iter().flat_map(sf_bake::BakeReport::failures));
                // Texture demand (textures.md §6, S3b): UV density per model + clusters per cell, after the cook (companions). It
                // drops the shared decoded models: no other chain here reads them.
                let demand = mw_bake::demand::bake_demand(&mut baker, &ext);
                match &demand {
                    Ok(d) => tell.failed("scene", each(&d.failures)),
                    Err(e) => tell.lines("scene", [("", e)]),
                }
                let _ = still.set((scene, chains, demand));
            });
        }),
        // Pipeline warm-up catalog (pipeline-warmup.md §7, W4a): the distinct specimens of the cooked
        // models and rigs, after the texture bake (alpha classes, companions).
        Chain::new("catalog", &["actors", "textures"], || {
            tell.during("catalog", || {
                let models = mw_bake::catalog::catalog_models(&db, &paths, &actors.get().expect("the actors ended").rig_keys);
                let made = mw_bake::catalog::bake_catalog(&mut baker.clone(), mw_bake::catalog::MwCatalogSource::new(models));
                tell.lines("catalog", made.as_ref().err().map(|e| ("", e)));
                let _ = catalog.set(made);
            });
        }),
    ])
    .map_err(leave)?;
    let (exterior, mut nav, interact, lamps, actors) = (ended(exterior), ended(nav), ended(interact), ended(lamps), ended(actors));
    let ((bodies, items), scripts, (delight, cook)) = (ended(items), ended(scripts), ended(images));
    let ((scene, chains, demand), catalog) = (ended(still), ended(catalog));
    print_actors(&actors);
    finishing.left.passing.extend(actors.unread);
    let anim = actors.anim;
    // The point from which the game may start (`mw_bake::early`): what follows it runs without. `run` saves again at its end.
    let fingerprint = sf_bake::Digest(fingerprint);
    let profile_changed = store.profile_fingerprint(&profile) != Some(fingerprint);
    inputs.save()?;
    let _may_start = mw_bake::early::may_start(&baker, &profile, &[sf_rockgen::bake::LIBRARY_STEP], nav.to_come().as_deref())?;
    // What the map and the waters read: neither the far field nor the rocks, which the end adds.
    let mut manifest = baker.manifest();
    let unsolid: Arc<std::sync::Mutex<Vec<String>>> = Arc::default();
    let (far, rocks, tiles) = (OnceLock::new(), OnceLock::new(), OnceLock::new());
    phase("distance", 0, false)?;
    let mut later = vec![
        // Far field (far-field.md): L1-L3 proxies and impostors over the exterior. It drops the shared decoded models at its
        // end: the other chain has none.
        Chain::new("far", &[], || {
            tell.unless_left("far", || {
                let made = mw_bake::far::bake_far(&mut baker.clone(), &db, &ext);
                tell.failed("far", made.failures());
                let _ = far.set(made);
            });
        }),
        // The one chain here that prints, as it goes.
        Chain::new("rocks, map, water", &[], || {
            // Rock variant libraries (rockgen.md "When generation runs", RG-2b): every class at the tunables' defaults.
            tell.unless_left("rocks", || {
                let made = bake_rock_libraries(&mut baker.clone());
                tell.failed("rocks", made.failures());
                let _ = rocks.set(made);
            });
            if progress.stopped() {
                return;
            }
            // The world map (map.md "Map bake"): its own Baker over the products above, so no other step's key moves; a map that
            // cannot bake is reported, never a failed bake (the game starts without one).
            let view = mw_bake::map::ProductView { store: store.clone(), manifest: manifest.clone() };
            let map = tell.unless_left("map", || map_part(&db, &view, &store, inputs.clone(), None, &mut finishing.left, progress)).flatten();
            if let Some(m) = &map {
                manifest.merge(m);
            }
            if progress.stopped() {
                return;
            }
            // The world's running waters on the baked ground and what stands on it (water-adapter.md): solved once, kept beside the
            // store for the game.
            tell.unless_left("water", || {
                let waters = Instant::now();
                let mut baker = baker.clone();
                mw_bake::water::register(&mut baker, &db, nav.world.clone());
                let baker = Arc::new(baker);
                let solids = |ws: &str| {
                    let unsolid = unsolid.clone();
                    sf_water::solids::baked(baker.clone(), sf_world::WorldspaceId::new(ws), move |e| {
                        eprintln!("what stands in the water, {e}; left out");
                        unsolid.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(e);
                    })
                };
                let terrain = |ws: &str| sf_terrain::bake::BakedTerrain::new(store.clone(), &manifest, sf_world::WorldspaceId::new(ws));
                sf_water::network::world::solve_ahead(&db, store.root(), terrain, solids, |id, a| {
                    finishing.left.passing.extend(a.trouble.iter().map(|t| format!("water {id}: {t}")));
                    match &a.network {
                        Ok(n) => println!(
                            "water {id}: {} cells, {}, at rest: {}, {:.2} m3/s in, {:.2?} out, {} falls, left out {:?} ({:.1?} so far)",
                            n.cells().count(), if a.loaded { "kept" } else { "solved" }, n.rest.settled, n.rest.inflow, n.rest.outflow, n.falls().len(), n.dropped, waters.elapsed()
                        ),
                        Err(e) => {
                            eprintln!("water {id}: no water, {e:?}; the world keeps its own");
                            finishing.left.lasting.push(format!("water {id}: no water, {e:?}"));
                            progress.failed("water", format!("{id}: {e:?}"));
                        }
                    }
                });
            });
        }),
    ];
    // The walking tiles away from the start (`ai.nav.bake.start_first`), on what the first part read; without it all are made.
    if let Some(rest) = &nav.rest {
        let (tiles, tell) = (&tiles, &tell);
        later.push(Chain::new("walking tiles", &[], move || {
            tell.during("walking tiles", || {
                let made = rest.bake(tell.baker);
                tell.failed("walking tiles", made.failures());
                let _ = tiles.set(made);
            });
        }));
    } else {
        // Its part counts as made once each of its works has ended.
        tell.during("walking tiles", || ());
    }
    let behind = side_by_side(progress, at_once, later).map_err(leave)?;
    #[cfg(test)]
    tests::saw_steps(&baker);
    phase("finish", 0, false)?;
    // What the player left for later: its old products stay listed, and nothing says that the bake is whole.
    let left_out = progress.passed_by();
    let without = |work: &str| left_out.iter().any(|w| w == work);
    let (far, rocks) = (ended_or_left(far, without("far")), ended_or_left(rocks, without("rocks")));
    if let Some(done) = tiles.into_inner() {
        nav.add(done);
    }
    // What failed without failing the bake: a step's refusal comes again with the same inputs, the disk's may not.
    finishing.left.products(&baker);
    let refused: Vec<String> = baker.failures().into_iter().filter(|(k, _)| k.step == sf_water::solids::STEP).map(|(k, _)| format!("{}: ", k.subject)).collect();
    let unsolid = std::mem::take(&mut *unsolid.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
    finishing.left.passing.extend(unsolid.into_iter().filter(|e| !refused.iter().any(|k| e.starts_with(k))));
    finishing.left.lasting.extend(textures.warnings.iter().map(|w| format!("texture profile: {w}")));
    // The tiles of solids the solves asked for: the game lays the same ones on its ground.
    manifest.merge(&baker.manifest());
    let save = Instant::now();
    inputs.save()?;
    if left_out.is_empty() {
        store.save_manifest(&profile, &manifest)?;
        store.save_profile_fingerprint(&profile, &fingerprint)?;
    } else {
        let kept = store.save_without(&profile, &manifest, &left_steps(&left_out), &fingerprint)?;
        println!("left for later: {}; {kept} older products stay listed for it", left_out.join(", "));
    }
    let saved = save.elapsed();

    let analyze = Instant::now();
    let summary = BakeSummary::analyze(&report, &store, inputs.vfs(), &models);
    print!("\n{summary}");
    println!("(summary analysis {:.2?})", analyze.elapsed());
    print!("{}", mw_bake::collision::report(&store, &manifest, &models));
    println!(
        "\nexterior: {} placements ({} grounded); model bounds {:.2?}, source {:.2?}, index {:.2?}, terrain {:.2?} ({} products)",
        exterior.placements,
        exterior.grounded,
        exterior.bounds,
        exterior.source_build,
        exterior.index,
        exterior.terrain,
        exterior.terrain_products
    );
    // T5 (textures.md §9): terrain layers with pack companions (`terrain.layers` time is in the step table).
    println!("terrain layers: {layer_count}, {layer_normals} with a normal map, {layer_arms} with ARM; arrays at {}²", exterior.ground_edge);
    println!(
        "interiors: {} indexed in {:.2?}; door links {}, unresolved link ends {}",
        exterior.interiors, exterior.interior_index, exterior.door_links, exterior.unresolved_link_ends
    );
    // Every step the model table above doesn't show: world, terrain, far field.
    for (step, s) in baker.step_stats() {
        if !report.steps.contains_key(step) {
            println!(
                "  {step:20} built {:5} hit {:5} run {:7.2} s (summed over threads)",
                s.built,
                s.hits,
                s.run_time.as_secs_f64()
            );
        }
    }
    for (key, error) in exterior.failures.iter().take(10) {
        eprintln!("  failed: {key}: {error}");
    }
    match &far {
        Some(far) => println!("far field: {} products in {:.2?}", far.products.len(), far.elapsed),
        None => println!("far field: left for later"),
    }
    let blend_far = mw_bake::far::blended_proxy_summary(&manifest, &store);
    println!(
        "blended far proxies (B5): {} FAR_PROXY activators; L1 {} nodes ({} tris), L2 {} nodes ({} tris)",
        exterior.far_proxy_activators,
        blend_far.l1_nodes,
        blend_far.l1_triangles,
        blend_far.l2_nodes,
        blend_far.l2_triangles,
    );
    print_rest_cooks(&manifest, &store, &models);
    let far_failures: Vec<_> = far.iter().flat_map(sf_bake::BakeReport::failures).collect();
    for (key, error) in far_failures.iter().take(10) {
        eprintln!("  failed: {key}: {error}");
    }
    print_animation(&anim);
    print!("{bodies}{items}");
    print!("{scripts}");
    print!("{delight}");
    for (key, error) in delight.failures.iter().take(10) {
        eprintln!("  failed: {key}: {error}");
    }
    print!("{cook}");
    for (key, error) in cook.failures.iter().take(10) {
        eprintln!("  failed: {key}: {error}");
    }
    let mut scene_failed = 0;
    match &scene {
        Ok(cells) => {
            println!("static scene: {} cell tables in {:.2?}", cells.products.len(), cells.elapsed);
            scene_failed += print_failures(cells);
        }
        Err(e) => eprintln!("static scene: not baked: {e}"),
    }
    if let Some(chains) = &chains {
        println!("static scene: {} chains in {:.2?}", chains.products.len(), chains.elapsed);
        scene_failed += print_failures(chains);
    }
    let demand_failed = match &demand {
        Ok(d) => {
            print!("{d}");
            d.failures.iter().take(10).for_each(|(key, error)| eprintln!("  failed: {key}: {error}"));
            d.failures.len()
        }
        Err(e) => {
            eprintln!("texture.demand: not baked: {e}");
            1
        }
    };
    match &catalog {
        Ok(c) => println!(
            "pipeline.catalog: {} specimens ({} skinned), {} builtins; models {}, submeshes {}, skipped {}, failed {}",
            c.entries.len(),
            c.skinned(),
            c.builtins.len(),
            c.stats.models,
            c.stats.submeshes,
            c.stats.skipped,
            c.stats.failed
        ),
        Err(e) => eprintln!("pipeline.catalog: not baked: {e}"),
    }
    match &rocks {
        Some(rocks) => println!("rock libraries: {} classes in {:.2?}, {} failed", rocks.products.len(), rocks.elapsed, rocks.failures().count()),
        None => println!("rock libraries: left for later"),
    }
    let rocks_failed = rocks.as_ref().map_or(0, print_failures);
    print!("{nav}");
    for (key, error) in nav.failures.iter().take(10) {
        eprintln!("  failed: {key}: {error}");
    }
    println!("{interact}");
    for (key, error) in &interact.failures {
        eprintln!("  failed: {key}: {error}");
    }
    println!("{lamps}");
    for (key, error) in &lamps.failures {
        eprintln!("  failed: {key}: {error}");
    }
    let fingerprint_hex = fingerprint.hex();
    println!("profile fingerprint {} ({})", &fingerprint_hex[..12], if profile_changed { "changed since the last bake" } else { "unchanged" });
    println!("side by side, at most {at_once} at once (seconds; these overlap): models {:.1} s; then {before}; then {behind}", report.elapsed.as_secs_f64());
    println!(
        "load content {loaded:.2?}, prepare sources {prepared:.2?}, models {:.2?}, save memo + manifest {saved:.2?} ({} products), total {:.2?}",
        report.elapsed,
        manifest.products.len(),
        started.elapsed()
    );
    // Cooked, but not to be read back: only the summary looked.
    tell.lines(sf_model::steps::MeshCookStep::ID, summary.failed.iter().filter(|(path, _)| !broken.contains(path.as_str())).map(|(path, e)| (path.as_str(), e)));
    let mut errors = Vec::new();
    if !summary.failed.is_empty() {
        errors.push(format!("{} models failed to bake", summary.failed.len()));
    }
    errors.extend(lost_links(&exterior));
    if !exterior.failures.is_empty() {
        errors.push(format!("{} exterior products failed", exterior.failures.len()));
    }
    if !far_failures.is_empty() {
        errors.push(format!("{} far-field products failed", far_failures.len()));
    }
    if !anim.failures.is_empty() {
        errors.push(format!("{} animation products failed", anim.failures.len()));
    }
    if !items.failed.is_empty() {
        errors.push(format!("{} items.check pages failed", items.failed.len()));
    }
    let delight_failed = delight.failures.iter().filter(|(k, _)| k.step != mw_bake::delight::ROLES_STEP).count();
    if delight_failed > 0 {
        errors.push(format!("{delight_failed} de-lit texture products failed"));
    }
    if !cook.failures.is_empty() {
        errors.push(format!("{} cooked texture products failed", cook.failures.len()));
    }
    if let Err(e) = &scene {
        errors.push(format!("static scene not baked ({e})"));
    }
    if scene_failed > 0 {
        errors.push(format!("{scene_failed} static scene products failed"));
    }
    if demand_failed > 0 {
        errors.push(format!("{demand_failed} texture demand products failed"));
    }
    if !nav.failures.is_empty() {
        errors.push(format!("{} navmesh products failed", nav.failures.len()));
    }
    if !interact.failures.is_empty() {
        errors.push("furniture interactable defs failed".to_owned());
    }
    if !lamps.failures.is_empty() {
        errors.push("lamp emitters failed".to_owned());
    }
    if let Err(e) = &catalog {
        errors.push(format!("pipeline catalog not baked ({e})"));
    }
    if rocks_failed > 0 {
        errors.push(format!("{rocks_failed} rock library products failed"));
    }
    if scripts.errors() > 0 {
        errors.push(format!("{} legacy script products failed to translate or compile", scripts.errors()));
    }
    // The very last act: from here the next bake may find nothing to do.
    finishing.end(!errors.is_empty() || !left_out.is_empty())?;
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ").into()) }
}

/// Looks over what there is of the parts that are prepared again ([`Store::look_over`]); the bake then makes what it deleted. What could not
/// be read is told on its part, and returned.
fn look_over(store: &Store, profile: &str, progress: &Progress) -> Result<Vec<String>> {
    let steps = progress.to_look_over();
    if steps.is_empty() {
        return Ok(Vec::new());
    }
    let looked = store.look_over(profile, &steps, |n| progress.begin(LOOK_STAGE, n as u64), || progress.stopped(), || progress.add(1))?;
    println!("looked over {}: {} good, {} gone, {} damaged and deleted, {} not read", steps.join(", "), looked.good, looked.gone.len(), looked.damaged.len(), looked.trouble.len());
    let trouble: Vec<String> = looked.trouble.iter().map(|(key, e)| format!("{key}: {e}")).collect();
    // One line a kind: a folder that is locked refuses thousands.
    let mut kinds: Vec<(&str, usize, String)> = Vec::new();
    for (key, e) in &looked.trouble {
        match kinds.iter_mut().find(|(kind, ..)| *kind == key.step) {
            Some((_, n, _)) => *n += 1,
            None => kinds.push((&key.step, 1, format!("{}: {e}", key.subject))),
        }
    }
    for (kind, n, first) in kinds {
        progress.failed(kind, if n == 1 { first } else { format!("{first} ({n})") });
    }
    if looked.stopped || progress.stopped() { Err(Stopped.into()) } else { Ok(trouble) }
}

/// The line of the door links that lead nowhere.
fn lost_links(exterior: &world::ExteriorReport) -> Option<String> {
    (exterior.unresolved_link_ends > 0).then(|| format!("{} door link ends lead to unindexed worldspaces", exterior.unresolved_link_ends))
}

/// Bakes the map layers the records name (every `sf.map.layer`), each in its own style, reading `view` and
/// writing `write`. Returns the map steps' manifest; prints the report, `left` keeps what did not bake and `progress` is told of it. `pictures`: where to put the assembled images.
fn map_part(
    db: &Arc<sf_records::RecordDb>,
    view: &mw_bake::map::ProductView,
    write: &Store,
    inputs: Arc<dyn sf_bake::Inputs>,
    pictures: Option<&std::path::Path>,
    left: &mut sf_bake::Leftovers,
    progress: &Progress,
) -> Option<sf_bake::Manifest> {
    use mw_bake::map::{assemble_image, bake_map, write_png};
    let layers: Vec<sf_map::MapLayerId> = db.iter::<sf_map::MapLayer>().map(|(id, _)| sf_map::MapLayerId(id.clone())).collect();
    if layers.is_empty() {
        println!("map: no sf.map.layer record; not baked");
        return None;
    }
    let mut merged = sf_bake::Manifest::default();
    for layer in layers {
        let styles: Vec<sf_records::RecordId> =
            if pictures.is_some() { db.iter::<sf_map_bake::MapStyle>().map(|(id, _)| id.clone()).collect() } else { Vec::new() };
        match bake_map(write.clone(), inputs.clone(), db.clone(), view, &layer, &styles) {
            Ok(reports) => {
                for r in reports {
                    println!("{r}");
                    if let Some(dir) = pictures {
                        let style = sf_records::RecordId::new(&r.style);
                        match assemble_image(write, &r.manifest, &layer, &style, &r.index, 4096) {
                            Ok((w, h, rgba)) => {
                                let path = dir.join(format!("{}.png", r.style.replace('.', "_")));
                                match write_png(&path, w, h, rgba) {
                                    Ok(()) => println!("map picture {w}x{h}: {}", path.display()),
                                    Err(e) => eprintln!("map picture {}: {e}", path.display()),
                                }
                            }
                            Err(e) => eprintln!("map picture: {e}"),
                        }
                    }
                    merged.merge(&r.manifest);
                }
            }
            Err(e) => {
                eprintln!("map {}: not baked: {e}", layer.0.as_str());
                left.error(&format!("map {}: not baked", layer.0.as_str()), &e);
                progress.failed("map", format!("{}: {e}", layer.0.as_str()));
            }
        }
    }
    Some(merged)
}

/// `bevyrrowind bake --only-map`: the map alone. The profile's store (`cache`) is only read; the map goes into `map_out`
/// (default: the same store, whose profile manifest then lists the new map products, so the game finds them; another map
/// ends the last bake's finish, which names its manifest: [`sf_bake::Look::Manifest`]).
pub fn run_map(install: &MorrowindInstall, cache: Option<PathBuf>, map_out: Option<PathBuf>, map_png: Option<PathBuf>) -> Result {
    let root = cache_root(cache)?;
    let crate::mods::ProfileContent { vfs, content, .. } = crate::mods::load_content(install, false)?;
    let db = Arc::new(content.db);
    let vfs = Arc::new(vfs);
    let read = Store::open(&root)?;
    let profile = mw_bake::profile_name(install);
    let mut manifest = read.load_manifest(&profile)?;
    let separate = map_out.is_some();
    let write_root = map_out.unwrap_or_else(|| root.clone());
    let write = Store::open(&write_root)?;
    println!("map: reading {} ({} products), writing {}", root.display(), manifest.products.len(), write_root.display());
    // The memo of file hashes goes beside the map products, never over the profile's own.
    let inputs = Arc::new(VfsInputs::new(vfs, install, write_root.join("filehash.memo")).with_records(db.clone()));
    let pictures = map_png.or_else(|| separate.then(|| write_root.join("pictures")));
    let view = mw_bake::map::ProductView { store: read, manifest: manifest.clone() };
    let map = map_part(&db, &view, &write, inputs.clone(), pictures.as_deref(), &mut sf_bake::Leftovers::default(), &Progress::default());
    inputs.save()?;
    let Some(map) = map.filter(|m| !m.products.is_empty()) else {
        return Err("no map baked".into());
    };
    if !separate {
        manifest.merge(&map);
        write.save_manifest(&profile, &manifest)?;
    }
    Ok(())
}

/// Prints at most ten of `report`'s failures and returns how many there were.
/// The `rockgen.library` products of every framework rock class (`sf_rockgen::ClassTable::builtin`) over the
/// `rockgen.boulder.*` / `rockgen.library.*` defaults. No consumer yet (the placement slice reads them).
fn bake_rock_libraries(baker: &mut sf_bake::Baker) -> sf_bake::BakeReport {
    use sf_rockgen::bake::{LIBRARY_SEED, LibraryStep};
    let step = LibraryStep::from_classes(
        sf_rockgen::ClassTable::builtin(),
        sf_rockgen::BoulderParams::default(),
        sf_rockgen::LibrarySettings::default(),
        LIBRARY_SEED,
    );
    let keys = step.keys();
    baker.register(step);
    baker.bake(&keys)
}

fn print_failures(report: &sf_bake::BakeReport) -> usize {
    let failures: Vec<_> = report.failures().collect();
    for (key, error) in failures.iter().take(10) {
        eprintln!("  failed: {key}: {error}");
    }
    failures.len()
}

/// Rest-pose cooks (weather.md bug B2): exterior models `mesh.cook` skips
/// for animation that now have far-field proxies.
fn print_rest_cooks(manifest: &sf_bake::Manifest, store: &Store, models: &std::collections::BTreeMap<String, mw_bake::ModelUse>) {
    let (mut rest_models, mut rest_placements, mut rest_skipped) = (0u32, 0u64, 0u32);
    let mut rest_top: Vec<(u32, &str)> = Vec::new();
    for (key, digest) in &manifest.products {
        if key.step != sf_model::steps::MeshRestStep::ID {
            continue;
        }
        match store.get(digest).ok().and_then(|b| sf_model::Cooked::from_bytes(&b).ok()) {
            Some(sf_model::Cooked::Static(_)) => {
                rest_models += 1;
                let uses = models.get(&key.subject).map_or(0, |u| u.placements);
                rest_placements += u64::from(uses);
                rest_top.push((uses, key.subject.as_str()));
            }
            _ => rest_skipped += 1,
        }
    }
    println!(
        "rest-pose cooks (mesh.rest): {rest_models} models ({rest_placements} placements, all cells) now far-field eligible; {rest_skipped} not static"
    );
    rest_top.sort_unstable_by(|a, b| b.cmp(a));
    for (uses, model) in rest_top.iter().take(8) {
        println!("  {uses:6} placements  {model}");
    }
}

/// What [`bake_actors`] made; [`print_actors`] and [`print_animation`] say it.
struct Actors {
    anim: mw_bake::anim::AnimBakeReport,
    rig_keys: Vec<sf_bake::ProductKey>,
    bodies: usize,
    rig_failures: Vec<(sf_bake::ProductKey, Arc<sf_bake::BakeError>)>,
    ragdolls: mw_bake::ragdoll::RagdollReport,
    unread: Vec<String>,
}

/// What a chain put into its cell.
fn ended<T>(cell: OnceLock<T>) -> T {
    cell.into_inner().expect("every chain ended, or its panic went on")
}

/// As [`ended`]; none for work that was left.
fn ended_or_left<T>(cell: OnceLock<T>, left: bool) -> Option<T> {
    if left { None } else { Some(ended(cell)) }
}

/// The steps of the `works` that were left ([`mw_bake::early::steps_of`]), the rocks' too.
fn left_steps(works: &[String]) -> Vec<&'static str> {
    let of = |work: &String| if work == "rocks" { &[sf_rockgen::bake::LIBRARY_STEP][..] } else { mw_bake::early::steps_of(work) };
    works.iter().flat_map(of).copied().collect()
}

/// Actor animation, then creature bodies cooked for their rig (`mesh.rig`,
/// character.md "Node-animated creatures"). Prints nothing: it runs beside others.
fn bake_actors(
    baker: &mut sf_bake::Baker,
    db: &Arc<sf_records::RecordDb>,
    vfs: &Arc<sf_vfs::Vfs>,
    anim_sources: &mw_bake::sources::AnimSources,
) -> Actors {
    let sets = mw_bake::anim::actor_sets(db, vfs);
    let anim = mw_bake::anim::bake_animation(baker, &sets, anim_sources);
    let rig_keys = sets.body_rig_keys();
    let mut keys = rig_keys.clone();
    keys.extend(held_rest_keys(db, vfs));
    let report = baker.bake(&keys);
    let rig_failures = report.failures().map(|(k, e)| (k.clone(), e.clone())).collect();
    Actors { anim, rig_keys, bodies: sets.bodies.len(), rig_failures, ragdolls: mw_bake::ragdoll::bake_ragdolls(baker, &sets), unread: sets.unread }
}

/// The creature rigs' line with their first failures, then the ragdolls.
fn print_actors(a: &Actors) {
    println!("creature rigs: {} bodies, {} failed", a.bodies, a.rig_failures.len());
    for (key, error) in a.rig_failures.iter().take(10) {
        eprintln!("  failed: {key}: {error}");
    }
    print_ragdolls(&a.ragdolls);
}

/// The `ragdoll.cook` census (physics-adapter.md "Ragdolls"); every row with
/// `BEVYRROWIND_RAGDOLL_REPORT=1`.
fn print_ragdolls(r: &mw_bake::ragdoll::RagdollReport) {
    let humanoid = r.rows.iter().filter(|x| x.humanoid).count();
    let clip_only = r.rows.iter().filter(|x| x.policy != sf_ragdoll::RagdollPolicy::Ragdoll).count();
    let (lo, hi) = r.rows.iter().fold((usize::MAX, 0), |(lo, hi), x| (lo.min(x.bodies), hi.max(x.bodies)));
    let (mlo, mhi) = r.rows.iter().fold((f32::MAX, 0.0f32), |(lo, hi), x| (lo.min(x.mass), hi.max(x.mass)));
    println!(
        "ragdolls: {} skeletons ({humanoid} humanoid, {} creature), {} failed, {clip_only} death-clip only; {lo}-{hi} bodies, {mlo:.1}-{mhi:.1} kg, {:.2} s",
        r.rows.len(),
        r.rows.len() - humanoid,
        r.failed.len(),
        r.wall.as_secs_f32()
    );
    for (s, e) in &r.failed {
        eprintln!("  ragdoll failed: {s}: {e}");
    }
    if std::env::var_os("BEVYRROWIND_RAGDOLL_REPORT").is_some() {
        for x in &r.rows {
            println!("  {:<44} {:>3} actors {:>2} bodies {:>2} hinges {:>7.1} kg {:?} {:?}", x.skeleton, x.actors, x.bodies, x.hinges, x.mass, x.policy, x.regions);
        }
    }
}

/// Held models (weapons, carried lights) as `mesh.rest` too: the step cooks
/// only models the plain cook skips for an animated node (a torch's flame),
/// which held props then show in their rest pose (`MwCharacters::held_model`).
fn held_rest_keys(db: &sf_records::RecordDb, vfs: &sf_vfs::Vfs) -> Vec<sf_bake::ProductKey> {
    use tes3::esp::{Light, LightFlags, Weapon};
    let lights = db.iter::<Light>().filter(|(_, l)| l.data.flags.contains(LightFlags::CAN_CARRY)).map(|(_, l)| l.mesh.as_str());
    let weapons = db.iter::<Weapon>().map(|(_, w)| w.mesh.as_str());
    let mut models: Vec<String> =
        lights.chain(weapons).filter_map(mw_world::model_path).filter(|m| sf_vfs::VfsPath::new(m).is_ok_and(|p| vfs.contains(&p))).collect();
    models.sort();
    models.dedup();
    models.iter().map(|m| sf_bake::ProductKey::new(sf_model::steps::MeshRestStep::ID, m.as_str())).collect()
}

/// The animation bake's line (bake-adapter.md "Animation") and its first failures.
fn print_animation(anim: &mw_bake::anim::AnimBakeReport) {
    println!(
        "animation: {} actor sets, {} files, {} group clips, {} graphs; phase 1 {:.2?}, phase 2 {:.2?}",
        anim.sets, anim.files, anim.group_clips, anim.graphs, anim.phase1, anim.phase2
    );
    // Library slots (animation-sources.md): source used, or the fallback and why.
    println!("animation sources: {} library clips retargeted", anim.library_clips);
    for line in &anim.slots {
        println!("  slot {line}");
    }
    for (key, error) in anim.failures.iter().take(10) {
        eprintln!("  failed: {key}: {error}");
    }
    // Cook verdicts (BG-193 foot lock): the slot plays its next candidate or its fallback. One line per clip (the
    // first skeleton's reason; the subject is `<target skeleton>|<anim.cook subject>`), with the skeletons when only some refuse it.
    let mut by_clip: std::collections::BTreeMap<&str, (Vec<&str>, &str)> = std::collections::BTreeMap::new();
    for (key, error) in &anim.rejected {
        let (skeleton, clip) = key.subject.split_once('|').map_or(("", key.subject.as_str()), |(s, anim)| (s, anim.rsplit('|').next().unwrap_or(anim)));
        by_clip.entry(clip).or_insert((Vec::new(), error.as_str())).0.push(skeleton);
    }
    if !by_clip.is_empty() {
        println!("animation: {} library clips rejected by the cook (their slots fall back)", by_clip.len());
    }
    let most = by_clip.values().map(|(s, _)| s.len()).max().unwrap_or(0);
    for (clip, (skeletons, error)) in by_clip {
        let why = error.split_once(mw_bake::anim::REJECTED).map_or(error, |(_, w)| w.trim_start_matches(": "));
        let which = if skeletons.len() < most { format!(": {}", skeletons.join(", ")) } else { String::new() };
        println!("  rejected: {clip} ({} skeletons{which}): {why}", skeletons.len());
    }
}

#[cfg(test)]
#[path = "bake_tests.rs"]
mod tests;
