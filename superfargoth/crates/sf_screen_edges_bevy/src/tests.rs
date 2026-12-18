use std::borrow::Cow;

use wesl::syntax::{ModulePath, PathOrigin};

use super::*;

/// The one module; it imports nothing.
struct Files;

impl wesl::Resolver for Files {
    fn resolve_source<'a>(&'a self, path: &ModulePath) -> Result<Cow<'a, str>, wesl::error::ResolveError> {
        if path.components.iter().map(String::as_str).eq(["screen_edges"]) {
            return Ok(Cow::Borrowed(include_str!("screen_edges.wesl")));
        }
        Err(wesl::error::ResolveError::ModuleNotFound(path.clone(), "no such file".to_string()))
    }
}

/// No GPU, no picture: linked as Bevy's shader cache does, validated by naga, and its uniform has
/// the layout the Rust side writes.
#[test]
fn the_shader_compiles_and_reads_what_the_component_writes() {
    let path = ModulePath { origin: PathOrigin::Package("sf_screen_edges_bevy".into()), components: vec!["screen_edges".into()] };
    let options = wesl::CompileOptions { imports: true, condcomp: true, visibility: false, strip: true, ..Default::default() };
    let wgsl = wesl::compile(&path, &options, &Files).map_err(|e| e.diagnostic().render_plain()).expect("links").to_string();
    let module = naga::front::wgsl::parse_str(&wgsl).map_err(|e| e.emit_to_string(&wgsl)).expect("parses");
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .map_err(|e| e.emit_to_string(&wgsl))
        .expect("validates");
    let span = module
        .types
        .iter()
        .find_map(|(_, t)| match &t.inner {
            naga::TypeInner::Struct { span, .. } if t.name.as_deref().is_some_and(|n| n.contains("ScreenEdges")) => Some(u64::from(*span)),
            _ => None,
        })
        .expect("the uniform");
    assert_eq!(span, ScreenEdges::min_size().get());
    assert!(module.entry_points.iter().any(|e| e.name == "fragment"), "the entry point Bevy's pipeline looks for");
}

#[test]
fn nothing_to_draw_is_no_pass() {
    let reaches = ScreenEdges { tint_reach: 0.5, rim_reach: 0.5, blur_reach: 0.5, blur_taps: 12.0, ..ScreenEdges::default() };
    assert_eq!(ScreenEdges::extract_component(&reaches), None);
    for one in [
        ScreenEdges { tint_sides: Vec4::X, ..reaches },
        ScreenEdges { darken: 0.1, ..reaches },
        ScreenEdges { desaturate: 0.1, ..reaches },
        ScreenEdges { blur: 0.1, ..reaches },
    ] {
        assert_eq!(ScreenEdges::extract_component(&one), Some(one));
    }
}
