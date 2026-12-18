//! Property paths and the property registry: parsing, reading and setting properties by
//! path, the errors for paths that cannot be set, and the agreement of the registry with
//! the IR and its wire schema.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::edits::{applied, nodes, path, perturb, representative_figures, set, tx};
use common::{OPTIONAL_IN_IR, find_axes, kitchen_sink_figure, panel_legend, single_line_figure};
use ironlab_ir::*;
use prost_reflect::{
    DescriptorPool, DynamicMessage, FieldDescriptor, Kind, MessageDescriptor, ReflectMessage,
    Value as WireValue,
};

// ---------------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------------

// Why: clients in every language write paths as dot-separated strings, and the viewer
// shows them back to the user, so parsing and display must be exact inverses and must
// split on dots only.
#[test]
fn a_path_parses_from_and_displays_as_dot_separated_field_names() {
    for text in [
        "title",
        "x.limits",
        "projection.view3d.azimuth_deg",
        "box",
        "line.colour.colour.r",
    ] {
        let parsed = path(text);
        assert_eq!(parsed.to_string(), text);
        assert_eq!(
            parsed.segments(),
            text.split('.').collect::<Vec<_>>().as_slice()
        );
        assert_eq!(PropertyPath::new(text.split('.')).unwrap(), parsed);
    }
}

// Why: an empty segment can never name a field, and accepting one would let `x..limits`
// and `x.limits` denote different entries of an overlay for the same property. The error
// must say where the empty segment is, so that a client can point at it.
#[test]
fn a_path_with_no_segments_or_an_empty_segment_is_rejected() {
    assert_eq!("".parse::<PropertyPath>(), Err(PathError::Empty));
    assert_eq!(
        PropertyPath::new(Vec::<String>::new()),
        Err(PathError::Empty)
    );
    for (text, position) in [(".", 0), (".x", 0), ("x.", 1), ("x..limits", 1)] {
        let result = text.parse::<PropertyPath>();
        assert!(
            matches!(&result, Err(PathError::EmptySegment { position: p, .. }) if *p == position),
            "{text:?}: {result:?}"
        );
    }
    assert!(matches!(
        PropertyPath::new(["x", ""]),
        Err(PathError::EmptySegment { position: 1, .. })
    ));
}

// Why: a path travels as a single dotted string, so a segment that contains a dot would
// be written as one path and read back as another; `new` must refuse it rather than
// create a path that does not survive the wire.
#[test]
fn a_segment_containing_a_dot_is_rejected() {
    assert_eq!(
        PropertyPath::new(["x.limits", "min"]),
        Err(PathError::SeparatorInSegment {
            segment: "x.limits".to_owned(),
            position: 0,
        })
    );
}

// Why: conflict detection and view reset compare paths by containment, which must work on
// whole segments; comparing strings would make `x.limits` contain an unrelated
// `x.limits_min`.
#[test]
fn containment_and_overlap_compare_whole_segments() {
    let limits = path("x.limits");
    assert!(limits.contains(&path("x.limits")));
    assert!(limits.contains(&path("x.limits.min")));
    assert!(!limits.contains(&path("x")));
    assert!(!limits.contains(&path("x.limits_min")));
    assert!(!limits.contains(&path("y.limits")));

    // Overlap is symmetric: an owner's set of `x` conflicts with a user's `x.limits`, and
    // an owner's set of `x.limits` with a user's `x`.
    assert!(limits.overlaps(&path("x")));
    assert!(path("x").overlaps(&limits));
    assert!(limits.overlaps(&path("x.limits")));
    assert!(limits.overlaps(&path("x.limits.max")));
    assert!(!limits.overlaps(&path("x.scale")));
    assert!(!limits.overlaps(&path("x.limits_min")));
}

// ---------------------------------------------------------------------------------
// The registry
// ---------------------------------------------------------------------------------

// Why: this is the test that keeps the registry honest. For every node of figures that
// together set every variant, every listed property must be readable (unless it depends on
// a variant or optional value that is not set), must hold a value of the listed type, and
// must accept its own value back without any change; and every listed property must be
// readable somewhere, so the registry lists nothing that `get` and `apply` cannot reach.
// The one exception is a fixed colour that validation refuses wherever it is set.
#[test]
fn every_registry_property_can_be_read_and_set_to_its_own_value_without_change() {
    let mut reached: BTreeMap<NodeKind, BTreeSet<PropertyPath>> = BTreeMap::new();
    for fig in representative_figures() {
        for (node, kind) in nodes(&fig) {
            assert_eq!(fig.node_kind(node), Some(kind), "{node}");
            for property in properties(kind) {
                let at = format!("{kind:?} {node} {}", property.path);
                match fig.get(node, &property.path) {
                    Ok(value) => {
                        match value.value_type() {
                            None => assert!(property.optional, "{at}: unset but not optional"),
                            Some(found) => assert_eq!(found, property.value_type, "{at}"),
                        }
                        let edit = Edit::Set {
                            node,
                            path: property.path.clone(),
                            value,
                        };
                        let (edited, inverse) = applied(&fig, &tx([edit])).unwrap_or_else(|e| {
                            panic!("{at}: setting its own value failed: {e:?}")
                        });
                        assert_eq!(
                            edited, fig,
                            "{at}: setting its own value changed the figure"
                        );
                        let (restored, _) = applied(&edited, &inverse).unwrap();
                        assert_eq!(restored, fig, "{at}: the inverse changed the figure");
                        reached.entry(kind).or_default().insert(property.path);
                    }
                    Err(EditError::InactiveVariant { .. } | EditError::AbsentValue { .. })
                        if property.conditional => {}
                    Err(error) => panic!("{at}: {error:?}"),
                }
            }
        }
    }
    // The bands of a contour and the faces of cells take their colours from the colour scale,
    // so a fixed colour there is refused by validation and no valid figure holds one.
    let refused = |kind: NodeKind, at: &PropertyPath| {
        (kind == NodeKind::Contour && path("fill.colour.colour").contains(at))
            || (kind == NodeKind::Cells && path("face.colour.colour").contains(at))
    };
    for kind in NodeKind::ALL {
        let unreached: Vec<String> = properties(kind)
            .into_iter()
            .filter(|p| !reached.get(&kind).is_some_and(|r| r.contains(&p.path)))
            .filter(|p| !refused(kind, &p.path))
            .map(|p| p.path.to_string())
            .collect();
        assert!(
            unreached.is_empty(),
            "{kind:?}: no representative figure reaches {unreached:?}"
        );
    }
}

/// Compiles the generated `.proto` files with `protox`.
fn descriptor_pool() -> DescriptorPool {
    struct Files(BTreeMap<String, String>);

    impl protox::file::FileResolver for Files {
        fn open_file(&self, name: &str) -> Result<protox::file::File, protox::Error> {
            match self.0.get(name) {
                Some(source) => protox::file::File::from_source(name, source),
                None => Err(protox::Error::file_not_found(name)),
            }
        }
    }

    let files: BTreeMap<String, String> = proto_files()
        .into_iter()
        .map(|(p, text)| (p.to_str().expect("UTF-8").replace('\\', "/"), text))
        .collect();
    let names: Vec<String> = files.keys().cloned().collect();
    let mut compiler = protox::Compiler::with_file_resolver(Files(files));
    compiler
        .open_files(&names)
        .expect("the generated files compile");
    compiler.descriptor_pool()
}

/// The flags of a settable path derived from the wire schema: whether it is optional, and
/// whether it lies below a oneof variant or an optional value.
type Flags = (bool, bool);

/// Collects the settable paths below a message of the wire schema, independently of the
/// registry: every field is a path, a singular message field (other than a list or a map)
/// is descended into, and a tagged value (a message whose only oneof is `kind`) is
/// flattened, so that the fields of each variant message are named directly below it.
/// The paths in `skip`, which are not settable, are left out with every path below them.
fn collect_paths(
    message: &MessageDescriptor,
    prefix: &str,
    conditional: bool,
    skip: &[&str],
    out: &mut BTreeMap<String, Flags>,
) {
    let tagged = message
        .oneofs()
        .any(|o| !o.is_synthetic() && o.name() == "kind");
    let fields: Vec<(prost_reflect::FieldDescriptor, bool)> = if tagged {
        message
            .fields()
            .flat_map(|variant| match variant.kind() {
                Kind::Message(inner) => inner.fields().map(|f| (f, true)).collect::<Vec<_>>(),
                _ => panic!("{} has a variant that is not a message", message.name()),
            })
            .collect()
    } else {
        message.fields().map(|f| (f, false)).collect()
    };
    for (field, in_variant) in fields {
        let at = format!("{prefix}{}", field.name());
        if skip.contains(&at.as_str()) {
            continue;
        }
        let optional = OPTIONAL_IN_IR.contains(&field.full_name());
        let below = conditional || in_variant;
        out.insert(at.clone(), (optional, below));
        if let Kind::Message(inner) = field.kind()
            && !field.is_list()
            && !field.is_map()
        {
            collect_paths(&inner, &format!("{at}."), below || optional, skip, out);
        }
    }
}

// Why: the registry is what the property editor offers and what clients rely on, so it
// must list exactly the settable fields of the IR, named as the wire schema names them,
// with the IR's optional properties marked optional and the properties below a variant or
// an optional value marked conditional. The expectation is independent of the registry:
// the registry is generated from the Rust IR types, whereas the wire declarations in
// `wire/` are written separately (and checked against the encoder by `proto_schema.rs`),
// and the optional and read-only fields are listed here by hand. A field added to the IR
// and the wire schema without a registry entry, or a registry path that does not follow
// the wire naming, fails here. Because the paths are exactly the wire field names, a
// renamed or removed path is also reported by `buf breaking` against main, which is how
// ADR 0008 asks for such changes to be reported.
//
// The figure node model changed these paths on purpose, while the schema has no users, and
// `buf breaking` reports each change: the artists' `display_name` is now `label`; the
// figure's `labels` are now `tags`; `panel_legends` is now `panels`, whose legend
// properties lie below `content.legend`; and the data table is a list of `DataArray` nodes
// whose `name` is their only settable property. Colour scales then removed the axes'
// `colourmap` and `clim`, replaced the colour-indexed and colour-mapped images by the
// scalar image, whose policies moved to its scale, and made the levels of a contour
// optional.
#[test]
fn the_registry_lists_exactly_the_settable_fields_of_the_wire_schema() {
    let pool = descriptor_pool();
    let read_only: &[&str] = &["id"];
    let cases: [(NodeKind, &str, &[&str]); 14] = [
        (
            NodeKind::Figure,
            "Figure",
            &[
                "schema_version",
                "id",
                "data",
                "colour_scales",
                "axes",
                "provenance",
                "panels",
            ],
        ),
        // The values of a data array change only through the data edits, so its array is
        // read-only, and its name is all that a property editor may set.
        (NodeKind::DataArray, "DataArray", &["id", "array"]),
        // The entries of a legend are structure that code writes, read but not set
        // through the registry, as the artists of an axes are.
        (
            NodeKind::Axes,
            "Axes",
            &["id", "artists", "legend.inside.entries"],
        ),
        (NodeKind::Series, "Series", read_only),
        (NodeKind::Contour, "Contour", read_only),
        (NodeKind::Quiver, "Quiver", read_only),
        (NodeKind::Surface, "Surface", read_only),
        (NodeKind::Image, "Image", read_only),
        (NodeKind::ScalarImage, "ScalarImage", read_only),
        (NodeKind::Bar, "Bar", read_only),
        (NodeKind::Stairs, "Stairs", read_only),
        (NodeKind::Cells, "Cells", read_only),
        // The entries of an indexed or categorical scale, and the colours of a listed
        // colourmap, are structure that code writes, read but not set through the
        // registry, as the entries of a legend are.
        (
            NodeKind::ColourScale,
            "ColourScale",
            &[
                "id",
                "kind.continuous.colourmap.colours",
                "kind.discrete.colourmap.colours",
                "kind.indexed.colours",
                "kind.categorical.categories",
            ],
        ),
        (NodeKind::Panel, "Panel", &["id", "content.legend.entries"]),
    ];
    for (kind, message, skip) in cases {
        let descriptor = pool
            .get_message_by_name(&format!("ironlab.ir.v0.{message}"))
            .expect("the message is generated");
        let mut expected = BTreeMap::new();
        collect_paths(&descriptor, "", false, skip, &mut expected);

        let registry = properties(kind);
        let listed: BTreeMap<String, Flags> = registry
            .iter()
            .map(|p| (p.path.to_string(), (p.optional, p.conditional)))
            .collect();
        assert_eq!(listed.len(), registry.len(), "{kind:?} lists a path twice");
        assert_eq!(listed, expected, "{kind:?}");
    }
}

// Why: the property editor shows the documentation of each property to users who have not
// read the Rust source.
#[test]
fn every_registry_property_is_documented() {
    for kind in NodeKind::ALL {
        for property in properties(kind) {
            assert!(
                !property.docs.trim().is_empty(),
                "{kind:?} {} is undocumented",
                property.path
            );
        }
    }
}

/// The leaves of the wire message of one node, keyed by their property paths.
type Leaves = BTreeMap<String, String>;

/// Renders a wire value so that equal values render equally; the entries of a map are
/// sorted, because reflection holds them in a hash map.
fn render(value: &WireValue) -> String {
    match value {
        WireValue::Map(entries) => {
            let mut rendered: Vec<String> = entries
                .iter()
                .map(|(key, item)| format!("{key:?}: {}", render(item)))
                .collect();
            rendered.sort();
            format!("{{{}}}", rendered.join(", "))
        }
        WireValue::List(items) => {
            let rendered: Vec<String> = items.iter().map(render).collect();
            format!("[{}]", rendered.join(", "))
        }
        other => format!("{other:?}"),
    }
}

/// Returns the variant field that is set in a tagged message (one whose only oneof is
/// `kind`), `Some(None)` when none is set, or `None` when the message is not tagged.
fn tagged_variant(message: &DynamicMessage) -> Option<Option<FieldDescriptor>> {
    let descriptor = message.descriptor();
    let tagged = descriptor
        .oneofs()
        .any(|o| !o.is_synthetic() && o.name() == "kind");
    tagged.then(|| descriptor.fields().find(|f| message.has_field(f)))
}

/// Collects the leaves of a wire message by the path convention of property paths, using
/// reflection over the generated schema only: a singular message field is descended into,
/// the variant of a tagged value is recorded at the value's path and its fields are named
/// directly below it, and a scalar, enum, list or map is a leaf.
fn flatten_wire(message: &DynamicMessage, prefix: &str, skip: &[&str], out: &mut Leaves) {
    for field in message.descriptor().fields() {
        if skip.contains(&field.name()) {
            continue;
        }
        let at = format!("{prefix}{}", field.name());
        if field.supports_presence() && !message.has_field(&field) {
            out.insert(at, "absent".to_owned());
            continue;
        }
        let value = message.get_field(&field);
        match &*value {
            WireValue::Message(inner) if !field.is_list() && !field.is_map() => {
                match tagged_variant(inner) {
                    None => flatten_wire(inner, &format!("{at}."), &[], out),
                    Some(None) => {
                        out.insert(at, "no variant".to_owned());
                    }
                    Some(Some(variant)) => {
                        out.insert(at.clone(), format!("variant {}", variant.name()));
                        if let WireValue::Message(fields) = &*inner.get_field(&variant) {
                            flatten_wire(fields, &format!("{at}."), &[], out);
                        }
                    }
                }
            }
            other => {
                out.insert(at, render(other));
            }
        }
    }
}

/// Returns the leaves of every node of a figure, in the order of [`nodes`], read from the
/// figure's Protocol Buffers encoding through the generated schema.
fn wire_leaves_by_node(fig: &Figure, pool: &DescriptorPool) -> Vec<Leaves> {
    let descriptor = pool
        .get_message_by_name("ironlab.ir.v0.Figure")
        .expect("the package declares Figure");
    let figure = DynamicMessage::decode(descriptor, fig.to_protobuf().as_slice())
        .expect("the generated schema decodes a figure");
    let mut all = Vec::new();
    let mut leaves = Leaves::new();
    flatten_wire(
        &figure,
        "",
        &["data", "colour_scales", "axes", "panels"],
        &mut leaves,
    );
    all.push(leaves);
    let data_field = figure.get_field_by_name("data").expect("Figure.data");
    let WireValue::List(data_list) = &*data_field else {
        panic!("Figure.data is a list");
    };
    for data in data_list {
        let WireValue::Message(data) = data else {
            panic!("a data array is a message");
        };
        let mut leaves = Leaves::new();
        flatten_wire(data, "", &[], &mut leaves);
        all.push(leaves);
    }
    let scales_field = figure
        .get_field_by_name("colour_scales")
        .expect("Figure.colour_scales");
    let WireValue::List(scales) = &*scales_field else {
        panic!("Figure.colour_scales is a list");
    };
    for scale in scales {
        let WireValue::Message(scale) = scale else {
            panic!("a colour scale is a message");
        };
        let mut leaves = Leaves::new();
        flatten_wire(scale, "", &[], &mut leaves);
        all.push(leaves);
    }
    let axes_field = figure.get_field_by_name("axes").expect("Figure.axes");
    let WireValue::List(axes_list) = &*axes_field else {
        panic!("Figure.axes is a list");
    };
    for axes in axes_list {
        let WireValue::Message(axes) = axes else {
            panic!("an axes is a message");
        };
        let mut leaves = Leaves::new();
        flatten_wire(axes, "", &["artists"], &mut leaves);
        all.push(leaves);
        let artists_field = axes.get_field_by_name("artists").expect("Axes.artists");
        let WireValue::List(artists) = &*artists_field else {
            panic!("Axes.artists is a list");
        };
        for artist in artists {
            let WireValue::Message(artist) = artist else {
                panic!("an artist is a message");
            };
            let Some(Some(variant)) = tagged_variant(artist) else {
                panic!("the kind of an artist is set");
            };
            let fields = artist.get_field(&variant);
            let WireValue::Message(fields) = &*fields else {
                panic!("an artist variant is a message");
            };
            let mut leaves = Leaves::new();
            flatten_wire(fields, "", &[], &mut leaves);
            all.push(leaves);
        }
    }
    let panels_field = figure.get_field_by_name("panels").expect("Figure.panels");
    let WireValue::List(panels) = &*panels_field else {
        panic!("Figure.panels is a list");
    };
    for panel in panels {
        let WireValue::Message(panel) = panel else {
            panic!("a panel is a message");
        };
        let mut leaves = Leaves::new();
        flatten_wire(panel, "", &[], &mut leaves);
        all.push(leaves);
    }
    all
}

// Why: clients in other languages address a property by the field names of the generated
// `.proto` files, so setting a path must change the wire field of that name, and nothing
// outside it on any node. Setting a property to its own value cannot detect a `get` and a
// `set` that agree on the wrong field (`pan_x` for `pan_y`, `y.limits` for `x.limits`);
// this test can, because it reads the result through the generated schema rather than
// through `get`.
#[test]
fn setting_a_path_changes_exactly_the_wire_field_of_that_name() {
    let pool = descriptor_pool();
    let (mut attempted, mut accepted) = (0, 0);
    for fig in representative_figures() {
        let before = wire_leaves_by_node(&fig, &pool);
        for (index, (node, kind)) in nodes(&fig).into_iter().enumerate() {
            for property in properties(kind) {
                let Ok(value) = fig.get(node, &property.path) else {
                    continue;
                };
                let changed = perturb(&value);
                if changed == value {
                    continue; // An absent optional value, or the only font set.
                }
                attempted += 1;
                let at = format!("{kind:?} {node} {}", property.path);
                let edit = Edit::Set {
                    node,
                    path: property.path.clone(),
                    value: changed,
                };
                let edited = match applied(&fig, &tx([edit])) {
                    Ok((edited, _)) => edited,
                    // Some perturbations (a swapped grid, a wider cell) make the figure invalid.
                    Err(EditError::Invalid(_)) => continue,
                    Err(error) => panic!("{at}: {error:?}"),
                };
                accepted += 1;
                let after = wire_leaves_by_node(&edited, &pool);
                assert_eq!(after.len(), before.len(), "{at}: the set changed the nodes");
                let named = property.path.to_string();
                let below = format!("{named}.");
                let mut changed_named_field = false;
                for (k, (old, new)) in before.iter().zip(&after).enumerate() {
                    let keys: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
                    for key in keys
                        .into_iter()
                        .filter(|key| old.get(*key) != new.get(*key))
                    {
                        assert!(
                            k == index && (*key == named || key.starts_with(&below)),
                            "{at}: changed the wire field {key} of node {k}: {:?} to {:?}",
                            old.get(key),
                            new.get(key)
                        );
                        changed_named_field = true;
                    }
                }
                assert!(changed_named_field, "{at}: changed no wire field");
            }
        }
    }
    assert!(
        accepted * 2 >= attempted,
        "only {accepted} of {attempted} perturbed sets were applied"
    );
}

// ---------------------------------------------------------------------------------
// Reading and setting by path
// ---------------------------------------------------------------------------------

// Why: the viewer drags a single camera angle or a single bound, so setting through the
// active variant must change exactly that field and leave its siblings alone.
#[test]
fn setting_a_field_of_the_active_variant_changes_only_that_field() {
    let fig = kitchen_sink_figure();
    let two_d = fig.axes[0].id; // manual x limits [0.5, 20]
    let three_d = fig.axes[4].id;

    let (edited, _) = applied(&fig, &tx([set(two_d, "x.limits.min", Value::Double(1.0))])).unwrap();
    let mut expected = fig.clone();
    expected.axes[0].x.limits = Limits::Manual {
        min: 1.0,
        max: 20.0,
    };
    assert_eq!(edited, expected);
    assert_eq!(
        edited.get(two_d, &path("x.limits")).unwrap(),
        Value::Limits(Limits::Manual {
            min: 1.0,
            max: 20.0
        })
    );

    let (edited, _) = applied(
        &fig,
        &tx([set(
            three_d,
            "projection.view3d.azimuth_deg",
            Value::Double(90.0),
        )]),
    )
    .unwrap();
    let mut expected = fig.clone();
    let Projection::ThreeD { view3d } = &mut expected.axes[4].projection else {
        panic!("the fixture axes is 3D");
    };
    view3d.azimuth_deg = 90.0;
    assert_eq!(edited, expected);
}

// Why: segments are Protocol Buffers field names, which clients in other languages see;
// the Rust spelling of a field (`box_`) and the name of a wire variant message
// (`three_d`) are not part of a path.
#[test]
fn paths_use_wire_field_names_and_flatten_variants() {
    let fig = kitchen_sink_figure();
    let two_d = fig.axes[0].id;
    let three_d = fig.axes[4].id;
    assert_eq!(fig.get(two_d, &path("box")).unwrap(), Value::Bool(false));
    assert_eq!(
        fig.get(three_d, &path("projection.view3d.pan_x")).unwrap(),
        Value::Double(0.1)
    );
    for (node, at) in [
        (two_d, "box_"),
        (three_d, "projection.three_d.view3d"),
        (two_d, "x.limits.manual.min"),
    ] {
        assert!(
            matches!(fig.get(node, &path(at)), Err(EditError::UnknownPath { .. })),
            "{at}"
        );
    }
}

// Why: a path through the wrong variant is a stale or mistaken edit (a 3D camera change
// sent to an axes that has become 2D) and must be refused as such, distinctly from a
// misspelled field, so that the overlay can drop it and a client can explain it.
#[test]
fn a_path_into_a_variant_that_is_not_set_is_an_inactive_variant() {
    let fig = kitchen_sink_figure();
    let two_d = fig.axes[1].id; // automatic x limits
    let contour = fig.axes[2].artists[0].id(); // automatic levels
    let quiver = fig.axes[3].artists[0].id(); // automatic scale
    let image = fig.axes[6].artists[0].id(); // on the xy plane
    let scale = fig.colour_scales[7].id; // continuous, transparent below
    for (node, at, value) in [
        (two_d, "projection.view3d.zoom", Value::Double(2.0)),
        (two_d, "projection.view3d", Value::View3d(View3d::default())),
        (two_d, "x.limits.min", Value::Double(0.0)),
        (contour, "levels.values", Value::Doubles(vec![1.0])),
        (quiver, "scale.value", Value::Double(2.0)),
        (image, "placement.plane.y", Value::Double(1.0)),
        (image, "placement.plane.x", Value::Unset),
        (
            scale,
            "kind.continuous.below.policy.colour",
            Value::Colour(Colour::BLACK),
        ),
        (
            scale,
            "kind.continuous.below.policy.colour.a",
            Value::Float(0.5),
        ),
        (scale, "kind.discrete.levels", Value::Unset),
    ] {
        let expected_path = path(at);
        assert!(
            matches!(
                fig.get(node, &expected_path),
                Err(EditError::InactiveVariant { edit: None, node: n, ref path }) if n == node && *path == expected_path
            ),
            "get {at}"
        );
        let mut edited = fig.clone();
        let result = edited.apply(&tx([set(node, at, value)]));
        assert!(
            matches!(
                result,
                Err(EditError::InactiveVariant { edit: Some(0), node: n, ref path }) if n == node && *path == expected_path
            ),
            "set {at}: {result:?}"
        );
        assert_eq!(edited, fig);
    }
}

// Why: a field below an absent optional value (the content of a missing title) has no
// value to read or change; setting the whole optional value is the way to create it.
#[test]
fn a_path_through_an_absent_optional_value_is_an_absent_value() {
    let fig = kitchen_sink_figure();
    let untitled = fig.axes[9].id; // no title and no legend
    let unnamed = fig.axes[1].artists[0].id(); // no label
    let image = fig.axes[6].artists[0].id(); // no pixel ranges
    for (node, at, value) in [
        (
            untitled,
            "title.text.content",
            Value::String("t".to_owned()),
        ),
        (untitled, "legend.inside.boxed", Value::Bool(true)),
        (unnamed, "label.text.content", Value::String("n".to_owned())),
        (image, "placement.columns.first", Value::Double(0.0)),
        (image, "placement.rows.last", Value::Double(0.0)),
    ] {
        assert!(
            matches!(
                fig.get(node, &path(at)),
                Err(EditError::AbsentValue { edit: None, .. })
            ),
            "get {at}"
        );
        let result = applied(&fig, &tx([set(node, at, value)]));
        assert!(
            matches!(result, Err(EditError::AbsentValue { edit: Some(0), .. })),
            "set {at}: {result:?}"
        );
    }
}

// Why: nodes and data change only through structural and data edits; a set of an
// identifier, a node list, the data table or the array of a data array must be refused
// with an error that says the property is read-only, so that a client does not conclude
// that the path is misspelled.
// The explicit entries of a legend are structure that code writes, as the artists of an
// axes are, so they are read-only in a panel and inside a plot area alike, and are not
// offered as properties.
#[test]
fn identifiers_node_lists_data_version_and_provenance_are_read_only() {
    let fig = kitchen_sink_figure();
    let axes = fig.axes[0].id;
    let artist = fig.axes[0].artists[0].id();
    let inside = fig
        .axes
        .iter()
        .find(|axes| matches!(axes.legend, Some(Legend::Inside(_))))
        .expect("the kitchen-sink figure has an inside legend")
        .id;
    let explicit_panel = fig
        .panels
        .iter()
        .find(|panel| !panel_legend(panel).entries.is_auto())
        .expect("the kitchen-sink figure has a panel of explicit entries")
        .id;
    let data = fig.data[0].id;
    for kind in [NodeKind::Panel, NodeKind::Axes] {
        assert!(
            properties(kind)
                .iter()
                .all(|p| !p.path.to_string().ends_with("entries")),
            "{kind:?} offers its entries as a property"
        );
    }
    for (node, at) in [
        (explicit_panel, "content.legend.entries"),
        (explicit_panel, "id"),
        (inside, "legend.inside.entries"),
        (fig.id, "id"),
        (fig.id, "schema_version"),
        (fig.id, "provenance"),
        (fig.id, "provenance.fonts"),
        (fig.id, "axes"),
        (fig.id, "data"),
        (fig.id, "panels"),
        (data, "id"),
        (data, "array"),
        (data, "array.shape"),
        (axes, "id"),
        (axes, "artists"),
        (artist, "id"),
    ] {
        assert!(
            matches!(
                fig.get(node, &path(at)),
                Err(EditError::ReadOnly { edit: None, .. })
            ),
            "get {at}"
        );
        let mut edited = fig.clone();
        let result = edited.apply(&tx([set(node, at, Value::Bool(true))]));
        assert!(
            matches!(result, Err(EditError::ReadOnly { edit: Some(0), node: n, .. }) if n == node),
            "set {at}: {result:?}"
        );
        assert_eq!(edited, fig);
    }
}

// Why: a misspelled field, a field of another kind of node, or a path that continues
// below a number must be reported as an unknown path naming the node and the path.
#[test]
fn a_field_that_the_node_does_not_have_is_an_unknown_path() {
    let fig = kitchen_sink_figure();
    let axes = fig.axes[0].id; // manual x limits
    let line = fig.axes[0].artists[0].id();
    for (node, at) in [
        (fig.id, "colour"),
        (axes, "x.limts"),
        (axes, "x.limits.min.more"),
        (line, "levels"),
        (line, "line.line"),
        // A data array has a name, which is never drawn, and no label.
        (fig.data[0].id, "label"),
        (fig.data[0].id, "title"),
        // A panel holds its legend's properties below its content.
        (fig.panels[0].id, "boxed"),
        (fig.panels[0].id, "layout.columns"),
    ] {
        let expected_path = path(at);
        assert!(
            matches!(
                fig.get(node, &expected_path),
                Err(EditError::UnknownPath { edit: None, .. })
            ),
            "get {at}"
        );
        let result = applied(&fig, &tx([set(node, at, Value::Bool(true))]));
        assert!(
            matches!(
                result,
                Err(EditError::UnknownPath { edit: Some(0), node: n, ref path }) if n == node && *path == expected_path
            ),
            "set {at}: {result:?}"
        );
    }
}

// Why: a misspelled path must be reported as unknown in every state of the node. Were the
// error to depend on which variant or optional value happens to be set, a client could not
// tell a typo from a stale edit, and the overlay would report a typo as an entry that no
// longer applies.
#[test]
fn a_misspelled_path_is_unknown_whatever_variant_or_optional_value_is_set() {
    let fig = kitchen_sink_figure();
    let two_d = fig.axes[1].id; // automatic x limits
    let untitled = fig.axes[9].id; // no title
    for (node, at) in [
        (two_d, "projection.view3d.azimth_deg"),
        (two_d, "x.limits.minimum"),
        (untitled, "title.contnt"),
    ] {
        let expected_path = path(at);
        assert!(
            matches!(
                fig.get(node, &expected_path),
                Err(EditError::UnknownPath { edit: None, .. })
            ),
            "get {at}"
        );
        let result = applied(&fig, &tx([set(node, at, Value::Double(1.0))]));
        assert!(
            matches!(
                &result,
                Err(EditError::UnknownPath { edit: Some(0), node: n, path }) if *n == node && *path == expected_path
            ),
            "set {at}: {result:?}"
        );
    }
}

// Why: parameter names are arbitrary Unicode text that may contain dots, and link groups
// and explicit levels are lists, so none of their entries can be addressed by path
// segments; a client changes them by setting the whole value, which must keep every name
// exactly as given.
#[test]
fn parameters_links_and_level_values_are_set_whole_and_not_addressed_by_segments() {
    let fig = kitchen_sink_figure();
    let explicit = fig.axes[2].artists[1].id(); // explicit levels
    for (node, at) in [
        (fig.id, "parameters.converged"),
        (fig.id, "parameters.k–ω SST"),
        (fig.id, "links.0"),
        (explicit, "levels.values.0"),
    ] {
        assert!(
            matches!(
                fig.get(node, &path(at)),
                Err(EditError::UnknownPath { edit: None, .. })
            ),
            "get {at}"
        );
    }
    let parameters = BTreeMap::from([
        ("k–ω SST".to_owned(), Parameter::String("ω".to_owned())),
        ("re.number".to_owned(), Parameter::Number(1.0e5)),
    ]);
    let (edited, _) = applied(
        &fig,
        &tx([set(
            fig.id,
            "parameters",
            Value::Parameters(parameters.clone()),
        )]),
    )
    .unwrap();
    assert_eq!(edited.parameters, parameters);
    assert_eq!(
        edited.get(fig.id, &path("parameters")).unwrap(),
        Value::Parameters(parameters)
    );
}

// Why: a set on a node that does not exist must be refused rather than ignored.
#[test]
fn reading_or_setting_a_property_of_an_unknown_node_fails() {
    let fig = kitchen_sink_figure();
    let missing = NodeId(u64::MAX);
    assert!(matches!(
        fig.get(missing, &path("title")),
        Err(EditError::UnknownNode { edit: None, node }) if node == missing
    ));
    assert!(matches!(
        applied(&fig, &tx([set(missing, "title", Value::Unset)])),
        Err(EditError::UnknownNode { edit: Some(0), node }) if node == missing
    ));
}

// Why: values are typed only when applied, so a value of the wrong type (including a
// number of the wrong width) must be refused, and the error must name the type the
// property expects so that a client can correct it.
#[test]
fn a_value_of_the_wrong_type_is_refused_with_the_expected_type() {
    let fig = kitchen_sink_figure();
    let axes = fig.axes[0].id;
    let line = fig.axes[0].artists[0].id();
    let image = fig.axes[6].artists[0].id();
    let scale = fig.colour_scales[7].id;
    for (node, at, value, expected, found) in [
        (
            axes,
            "x.limits",
            Value::Double(1.0),
            ValueType::Limits,
            Some(ValueType::Double),
        ),
        // A policy is not a colour specification, and a plane is not a contour placement,
        // although each pair looks alike.
        (
            scale,
            "non_finite.policy",
            Value::ColourSpec(ColourSpec::Auto),
            ValueType::OutOfRange,
            Some(ValueType::ColourSpec),
        ),
        (
            image,
            "placement.plane",
            Value::ContourPlacement(ContourPlacement::default()),
            ValueType::ImagePlane,
            Some(ValueType::ContourPlacement),
        ),
        (
            image,
            "placement",
            Value::PixelRange(PixelRange {
                first: 0.0,
                last: 1.0,
            }),
            ValueType::ImagePlacement,
            Some(ValueType::PixelRange),
        ),
        (
            line,
            "visible",
            Value::UInt32(1),
            ValueType::Bool,
            Some(ValueType::UInt32),
        ),
        (
            fig.id,
            "layout.rows",
            Value::Double(2.0),
            ValueType::UInt32,
            Some(ValueType::Double),
        ),
        (
            fig.id,
            "background.r",
            Value::Double(0.5),
            ValueType::Float,
            Some(ValueType::Double),
        ),
        (axes, "x.limits", Value::Unset, ValueType::Limits, None),
        (line, "visible", Value::Unset, ValueType::Bool, None),
    ] {
        let mut edited = fig.clone();
        let result = edited.apply(&tx([set(node, at, value)]));
        assert!(
            matches!(
                result,
                Err(EditError::TypeMismatch { edit: Some(0), node: n, expected: e, found: f, .. })
                    if n == node && e == expected && f == found
            ),
            "{at}: {result:?}"
        );
        assert_eq!(edited, fig);
    }
}

// Why: `Unset` is how a user removes a title, a legend or the z data of a line, and how a
// client creates such a value is by setting the whole value; both must work, and must be
// read back as `Unset` and as the value respectively.
#[test]
fn unset_clears_an_optional_property_and_a_whole_value_creates_it() {
    let fig = kitchen_sink_figure();
    let titled = fig.axes[0].id;
    let untitled = fig.axes[9].id;
    let three_d_line = fig.axes[4].artists[0].id();

    let (edited, _) = applied(
        &fig,
        &tx([
            set(titled, "title", Value::Unset),
            set(titled, "legend", Value::Unset),
            set(three_d_line, "z", Value::Unset),
            set(untitled, "title", Value::Title(Title::new("new"))),
        ]),
    )
    .unwrap();
    assert_eq!(edited.get(titled, &path("title")).unwrap(), Value::Unset);
    assert_eq!(find_axes(&edited, titled).legend, None);
    let Artist::Series(line) = &edited.axes[4].artists[0] else {
        panic!("the fixture artist is a series");
    };
    assert_eq!(line.z, None);
    assert_eq!(
        edited.get(untitled, &path("title.text.content")).unwrap(),
        Value::String("new".to_owned())
    );
}

// Why: the placement of an image is edited a field at a time from the property editor
// (a wall chosen, a pixel centre dragged, a range given or taken away, a colour picked
// for the values that the policy of its scale paints), and each part follows a different
// rule of the walk: the plane is a tagged value whose offset exists only under the plane
// that has it and may be absent, the ranges are optional values created and cleared
// whole, and the colour of a policy exists only under a fixed colour. Each must be pathed
// as the value it mirrors (a contour plane, an optional title, a fixed colour
// specification) or the editor's rows for images would be dead, and the inverse must undo
// the lot.
#[test]
fn an_image_is_edited_through_its_plane_its_ranges_and_the_colour_of_a_policy() {
    let fig = kitchen_sink_figure();
    let image = fig.axes[5].artists[2].id(); // on the xz wall, with columns and no rows
    let mapped = fig.axes[7].artists[0].id(); // on the floor
    let scale = fig.colour_scales[7].id; // the scale of `mapped`, transparent below
    let (edited, inverse) = applied(
        &fig,
        &tx([
            set(
                image,
                "placement.plane",
                Value::ImagePlane(ImagePlane::Yz { x: None }),
            ),
            set(image, "placement.plane.x", Value::Double(-2.5)),
            set(
                image,
                "placement.rows",
                Value::PixelRange(PixelRange {
                    first: 3.0,
                    last: 1.0,
                }),
            ),
            set(image, "placement.rows.last", Value::Double(0.0)),
            set(image, "placement.columns", Value::Unset),
            set(
                scale,
                "kind.continuous.below.policy",
                Value::OutOfRange(OutOfRange::Rgba {
                    colour: Colour::BLACK,
                }),
            ),
            set(
                scale,
                "kind.continuous.below.policy.colour.a",
                Value::Float(0.5),
            ),
            set(mapped, "placement.plane.z", Value::Double(4.0)),
        ]),
    )
    .unwrap();
    assert_eq!(
        edited.get(image, &path("placement")).unwrap(),
        Value::ImagePlacement(ImagePlacement {
            plane: ImagePlane::Yz { x: Some(-2.5) },
            columns: None,
            rows: Some(PixelRange {
                first: 3.0,
                last: 0.0,
            }),
        })
    );
    assert_eq!(
        edited.get(image, &path("placement.plane.x")).unwrap(),
        Value::Double(-2.5)
    );
    assert_eq!(
        edited.get(image, &path("placement.columns")).unwrap(),
        Value::Unset
    );
    assert_eq!(
        edited
            .get(scale, &path("kind.continuous.below.policy"))
            .unwrap(),
        Value::OutOfRange(OutOfRange::Rgba {
            colour: Colour::rgba(0.0, 0.0, 0.0, 0.5),
        })
    );
    assert_eq!(
        edited.get(mapped, &path("placement.plane")).unwrap(),
        Value::ImagePlane(ImagePlane::Xy { z: Some(4.0) })
    );
    let (restored, _) = applied(&edited, &inverse).unwrap();
    assert_eq!(restored, fig);
}

// Why: a transaction can switch limits to manual and then adjust one bound, because each
// edit sees the figure as the edits before it left it; in the opposite order the bound is
// set while the limits are still automatic, which must fail and leave nothing applied.
#[test]
fn a_later_edit_sees_the_variant_set_by_an_earlier_edit() {
    let (fig, axes, _) = single_line_figure();
    let (edited, _) = applied(
        &fig,
        &tx([
            set(
                axes,
                "x.limits",
                Value::Limits(Limits::Manual { min: 0.0, max: 1.0 }),
            ),
            set(axes, "x.limits.max", Value::Double(5.0)),
        ]),
    )
    .unwrap();
    assert_eq!(
        find_axes(&edited, axes).x.limits,
        Limits::Manual { min: 0.0, max: 5.0 }
    );

    let mut reversed = fig.clone();
    let result = reversed.apply(&tx([
        set(axes, "x.limits.max", Value::Double(5.0)),
        set(
            axes,
            "x.limits",
            Value::Limits(Limits::Manual { min: 0.0, max: 1.0 }),
        ),
    ]));
    assert!(
        matches!(
            result,
            Err(EditError::InactiveVariant { edit: Some(0), .. })
        ),
        "{result:?}"
    );
    assert_eq!(reversed, fig);
}

// Why: the figure node model renamed three paths on purpose, while the schema has no
// users, so that `label` means only text drawn beside what it identifies: an artist's
// `display_name` is now its `label`, the figure's `labels` are now its `tags`, and the
// figure's `panel_legends` are now its `panels`. The old paths must be unknown rather
// than kept as aliases, so that no client goes on writing them, and the new ones must
// read and set the properties that the old ones did.
#[test]
fn the_renamed_paths_are_known_only_by_their_new_names() {
    let fig = kitchen_sink_figure();
    let named = fig.axes[0].artists[0].id(); // a line with a label
    for (node, at) in [
        (named, "display_name"),
        (named, "display_name.content"),
        (fig.id, "labels"),
        (fig.id, "panel_legends"),
    ] {
        assert!(
            matches!(
                fig.get(node, &path(at)),
                Err(EditError::UnknownPath { edit: None, .. })
            ),
            "get {at}"
        );
    }
    for kind in NodeKind::ALL {
        for property in properties(kind) {
            let at = property.path.to_string();
            assert!(
                !at.contains("display_name") && at != "labels" && at != "panel_legends",
                "{kind:?} still lists {at}"
            );
        }
    }

    let (edited, inverse) = applied(
        &fig,
        &tx([
            set(named, "label", Value::Label(Label::new("$u_\\infty$"))),
            set(
                named,
                "label.text.interpreter",
                Value::Interpreter(Interpreter::None),
            ),
            set(fig.id, "tags", Value::Strings(vec!["renamed".to_owned()])),
        ]),
    )
    .unwrap();
    assert_eq!(
        edited.artist(named).unwrap().1.label_text(),
        Some(&Text::plain("$u_\\infty$"))
    );
    assert_eq!(edited.tags, ["renamed"]);
    let (restored, _) = applied(&edited, &inverse).unwrap();
    assert_eq!(restored, fig);
}

// Why: the name of a data array identifies it to tools such as the inspector and is never
// drawn, so it is the one property of a data array that an editor may set; it is optional,
// so it is created by a set and removed by `Unset`, and the inverse restores it.
#[test]
fn the_name_of_a_data_array_is_set_and_unset_by_path() {
    let fig = kitchen_sink_figure();
    let named = fig.data.iter().find(|d| d.name.is_some()).unwrap();
    let unnamed = fig.data.iter().find(|d| d.name.is_none()).unwrap();
    assert_eq!(
        fig.get(named.id, &path("name")).unwrap(),
        Value::String(named.name.clone().unwrap())
    );
    assert_eq!(fig.get(unnamed.id, &path("name")).unwrap(), Value::Unset);

    let (edited, inverse) = applied(
        &fig,
        &tx([
            set(
                unnamed.id,
                "name",
                Value::String("pressure (Pa)".to_owned()),
            ),
            set(named.id, "name", Value::Unset),
        ]),
    )
    .unwrap();
    assert_eq!(
        edited.data_array(unnamed.id).unwrap().name.as_deref(),
        Some("pressure (Pa)")
    );
    assert_eq!(edited.data_array(named.id).unwrap().name, None);
    let mut expected = fig.clone();
    expected.data_array_mut(unnamed.id).unwrap().name = Some("pressure (Pa)".to_owned());
    expected.data_array_mut(named.id).unwrap().name = None;
    assert_eq!(edited, expected, "a set of a name changed something else");
    let (restored, _) = applied(&edited, &inverse).unwrap();
    assert_eq!(restored, fig);

    let registry = properties(NodeKind::DataArray);
    assert_eq!(
        registry
            .iter()
            .map(|p| p.path.to_string())
            .collect::<Vec<_>>(),
        ["name"]
    );
    assert_eq!(registry[0].value_type, ValueType::String);
    assert!(registry[0].optional);
}

// ---------------------------------------------------------------------------------
// Bars, stairs, cells and the display of an axis
// ---------------------------------------------------------------------------------

/// Returns the identifier of the artist at `index` of the axes of the kitchen-sink figure
/// that holds its bars, stairs and cells (the axes without a title or legend), checking
/// that it is of the expected kind so that a reordered fixture fails here rather than as
/// a confusing edit error.
fn plain_artist(fig: &Figure, index: usize, kind: NodeKind) -> NodeId {
    let artist = &fig.axes[9].artists[index];
    assert_eq!(fig.node_kind(artist.id()), Some(kind), "artist {index}");
    artist.id()
}

// Why: the property editor adjusts a chart a value at a time: the fraction of the pitch a
// bar is wide, the offset of a column of bars in widths or in data units, the level from
// which bars rise, the width of fixed bars, the margin beyond the ends of the bars, the gap
// between cells along one direction, whether bars coloured by data show those colours on
// their faces, the opacities of bar edges, stair lines and cell edges, and the step
// position or base of stairs. Each of these must be addressable by the path that the wire
// schema names (a tagged value's single field named after its variant, as `legend.panel`
// is), must read back as set, and must be undone exactly by the inverse, or the editor's
// rows for these artists would be dead or would corrupt the figure on undo.
#[test]
fn bars_stairs_and_cells_are_edited_through_their_new_properties() {
    let fig = kitchen_sink_figure();
    let grouped = plain_artist(&fig, 0, NodeKind::Bar); // a pitch width, offset −1 widths
    let coloured = plain_artist(&fig, 1, NodeKind::Bar); // colour data through a scale
    let stacked = plain_artist(&fig, 3, NodeKind::Bar); // a width of 0.6, an absolute offset
    let sampled = plain_artist(&fig, 7, NodeKind::Stairs); // samples, step before, base 0
    let cells = plain_artist(&fig, 10, NodeKind::Cells); // gap { x: 0.1, y: 0.25 }
    let (edited, inverse) = applied(
        &fig,
        &tx([
            set(grouped, "width.pitch", Value::Double(0.5)),
            set(grouped, "offset.widths", Value::Double(1.0)),
            set(grouped, "base.constant", Value::Double(1.5)),
            set(grouped, "margin", Value::Double(0.0)),
            set(
                grouped,
                "orientation",
                Value::Orientation(Orientation::Horizontal),
            ),
            set(stacked, "width.constant", Value::Double(0.9)),
            set(stacked, "offset.absolute", Value::Double(-0.2)),
            set(coloured, "face.colour", Value::ColourSpec(ColourSpec::Auto)),
            set(coloured, "edge.opacity", Value::Double(0.25)),
            set(sampled, "data.step", Value::StepAt(StepAt::Mid)),
            set(sampled, "base", Value::Double(-2.0)),
            set(sampled, "line.opacity", Value::Double(0.75)),
            set(cells, "gap.x", Value::Double(0.5)),
            set(cells, "edge.opacity", Value::Double(0.0)),
        ]),
    )
    .unwrap();
    for (node, at, expected) in [
        (grouped, "width", Value::BarWidth(BarWidth::Pitch(0.5))),
        (grouped, "offset", Value::BarOffset(BarOffset::Widths(1.0))),
        (grouped, "base", Value::PerBar(PerBar::Constant(1.5))),
        (grouped, "margin", Value::Double(0.0)),
        (
            grouped,
            "orientation",
            Value::Orientation(Orientation::Horizontal),
        ),
        (stacked, "width", Value::BarWidth(BarWidth::Constant(0.9))),
        (
            stacked,
            "offset",
            Value::BarOffset(BarOffset::Absolute(-0.2)),
        ),
        (coloured, "face.colour", Value::ColourSpec(ColourSpec::Auto)),
        (coloured, "edge.opacity", Value::Double(0.25)),
        (sampled, "data.step", Value::StepAt(StepAt::Mid)),
        (sampled, "base", Value::Double(-2.0)),
        (sampled, "line.opacity", Value::Double(0.75)),
        (cells, "gap", Value::CellGap(CellGap { x: 0.5, y: 0.25 })),
        (cells, "edge.opacity", Value::Double(0.0)),
    ] {
        assert_eq!(edited.get(node, &path(at)).unwrap(), expected, "{at}");
    }
    let (restored, _) = applied(&edited, &inverse).unwrap();
    assert_eq!(restored, fig);
}

// Why: the property editor shows each line and each fill of an artist as a group of its
// own, so every such part must be settable whole and by each of its properties, and what is
// set must survive both file formats. Hiding a part must change its visibility alone: the
// colour, width, dash and opacity that it holds are what it is drawn with when it is shown
// again, so an edit that reset them would lose the user's styling. The inverse of each edit
// must restore the figure exactly.
#[test]
fn every_line_and_fill_of_an_artist_is_edited_whole_and_by_each_of_its_properties() {
    let fig = kitchen_sink_figure();
    let mut edited_parts: BTreeSet<(NodeKind, String)> = BTreeSet::new();
    for (node, kind) in nodes(&fig) {
        for property in properties(kind) {
            if !matches!(
                property.value_type,
                ValueType::LineStyle | ValueType::FillStyle
            ) {
                continue;
            }
            let part = property.path.to_string();
            let Ok(before) = fig.get(node, &property.path) else {
                continue; // The part belongs to a variant that this node does not hold.
            };
            let at = format!("{kind:?} {node} {part}");
            let member = |name: &str| format!("{part}.{name}");
            let with = |visible: bool, opacity: f64| match before.clone() {
                Value::LineStyle(line) => Value::LineStyle(LineStyle {
                    visible,
                    opacity,
                    ..line
                }),
                Value::FillStyle(fill) => Value::FillStyle(FillStyle {
                    visible,
                    opacity,
                    ..fill
                }),
                other => panic!("{at}: {other:?} is neither a line nor a fill"),
            };
            let (Value::Bool(visible), Value::Double(opacity)) = (
                fig.get(node, &path(&member("visible"))).unwrap(),
                fig.get(node, &path(&member("opacity"))).unwrap(),
            ) else {
                panic!("{at}: the visibility is a boolean and the opacity a number");
            };

            // Hiding the part changes its visibility and nothing else.
            let (hidden, inverse) = applied(
                &fig,
                &tx([set(node, &member("visible"), Value::Bool(false))]),
            )
            .unwrap_or_else(|e| panic!("{at}: {e:?}"));
            assert_eq!(
                hidden.get(node, &property.path).unwrap(),
                with(false, opacity),
                "{at}: a hidden part keeps its style"
            );
            assert_eq!(applied(&hidden, &inverse).unwrap().0, fig, "{at}");

            // Fading the part changes its opacity and nothing else.
            let (faded, inverse) = applied(
                &fig,
                &tx([set(node, &member("opacity"), Value::Double(0.375))]),
            )
            .unwrap_or_else(|e| panic!("{at}: {e:?}"));
            assert_eq!(
                faded.get(node, &property.path).unwrap(),
                with(visible, 0.375),
                "{at}"
            );
            assert_eq!(applied(&faded, &inverse).unwrap().0, fig, "{at}");

            // The whole part is set in one edit, and survives both file formats.
            let whole = with(false, 0.125);
            let (replaced, inverse) = applied(&fig, &tx([set(node, &part, whole.clone())]))
                .unwrap_or_else(|e| panic!("{at}: {e:?}"));
            assert_eq!(replaced.get(node, &property.path).unwrap(), whole, "{at}");
            assert_eq!(
                Figure::from_json(&replaced.to_json()).unwrap(),
                replaced,
                "{at}: JSON"
            );
            assert_eq!(
                Figure::from_protobuf(&replaced.to_protobuf()).unwrap(),
                replaced,
                "{at}: Protocol Buffers"
            );
            assert_eq!(applied(&replaced, &inverse).unwrap().0, fig, "{at}");

            edited_parts.insert((kind, part));
        }
    }
    let expected = [
        (NodeKind::Series, "line"),
        (NodeKind::Series, "fill"),
        (NodeKind::Series, "marker.face"),
        (NodeKind::Series, "marker.edge"),
        (NodeKind::Contour, "line"),
        (NodeKind::Contour, "fill"),
        (NodeKind::Quiver, "line"),
        (NodeKind::Surface, "face"),
        (NodeKind::Surface, "edge"),
        (NodeKind::Bar, "face"),
        (NodeKind::Bar, "edge"),
        (NodeKind::Stairs, "line"),
        (NodeKind::Stairs, "fill"),
        (NodeKind::Cells, "face"),
        (NodeKind::Cells, "edge"),
    ]
    .map(|(kind, part)| (kind, part.to_owned()));
    assert_eq!(edited_parts, BTreeSet::from(expected));
}

// Why: the binning record of a histogram is shown in the property editor, so the registry
// must list it, optional, on bars, stairs and cells alike, and reading it must return the
// record the artist holds, of one dimension for bars and stairs and of two for cells; an
// artist without a record reads as unset rather than failing, so that the editor can show
// that a plain bar chart was not binned.
#[test]
fn the_binning_record_of_bars_stairs_and_cells_is_listed_and_read() {
    let fig = kitchen_sink_figure();
    let binned_bars = plain_artist(&fig, 5, NodeKind::Bar);
    let plain_bars = plain_artist(&fig, 0, NodeKind::Bar);
    let binned_stairs = plain_artist(&fig, 6, NodeKind::Stairs);
    let binned_cells = plain_artist(&fig, 10, NodeKind::Cells);
    for kind in [NodeKind::Bar, NodeKind::Stairs, NodeKind::Cells] {
        let listed = properties(kind)
            .into_iter()
            .find(|property| property.path == path("binning"))
            .unwrap_or_else(|| panic!("{kind:?} does not list its binning record"));
        assert!(listed.optional, "{kind:?}: a binning record may be absent");
        assert!(
            !listed.docs.is_empty(),
            "{kind:?}: the record is documented"
        );
    }
    let record = |node| match fig.artist(node) {
        Some((_, Artist::Bar(a))) => a.binning.clone().map(Value::Binning),
        Some((_, Artist::Stairs(a))) => a.binning.clone().map(Value::Binning),
        Some((_, Artist::Cells(a))) => a.binning.clone().map(Value::Binning2d),
        other => panic!("{node} is not binned: {other:?}"),
    };
    for node in [binned_bars, binned_stairs, binned_cells] {
        assert_eq!(
            Some(fig.get(node, &path("binning")).unwrap()),
            record(node),
            "{node}"
        );
    }
    assert_eq!(fig.get(plain_bars, &path("binning")).unwrap(), Value::Unset);
    assert_eq!(
        fig.get(binned_bars, &path("binning.normalisation"))
            .unwrap(),
        Value::HistNorm(HistNorm::Density)
    );
}

// Why: a width of 0 draws nothing, a margin below 0 cuts the bars off at the box, and an
// opacity outside [0, 1] means nothing, and the property editor sends whatever the user
// types; the edit must be refused with the validation issue that explains it, leaving the
// figure as it was, rather than accepted and drawn as nothing. A gap outside [0, 1) of
// cells is refused in the same way.
#[test]
fn an_edit_that_makes_a_width_a_margin_a_gap_or_an_opacity_invalid_is_refused() {
    let fig = kitchen_sink_figure();
    let grouped = plain_artist(&fig, 0, NodeKind::Bar);
    let stacked = plain_artist(&fig, 3, NodeKind::Bar);
    let cells = plain_artist(&fig, 10, NodeKind::Cells);
    for (node, at, value, kind) in [
        (
            grouped,
            "width.pitch",
            Value::Double(0.0),
            IssueKind::InvalidBarWidth,
        ),
        (
            stacked,
            "width.constant",
            Value::Double(-1.0),
            IssueKind::InvalidBarWidth,
        ),
        (
            grouped,
            "offset.widths",
            Value::Double(f64::NAN),
            IssueKind::InvalidBarOffset,
        ),
        (
            grouped,
            "margin",
            Value::Double(-0.5),
            IssueKind::InvalidBarMargin,
        ),
        (cells, "gap.y", Value::Double(1.5), IssueKind::InvalidGap),
        (cells, "gap.x", Value::Double(-0.25), IssueKind::InvalidGap),
        (
            grouped,
            "edge.opacity",
            Value::Double(1.5),
            IssueKind::InvalidOpacity,
        ),
        (
            cells,
            "face.opacity",
            Value::Double(-0.5),
            IssueKind::InvalidOpacity,
        ),
    ] {
        let mut edited = fig.clone();
        let result = edited.apply(&tx([set(node, at, value)]));
        assert!(
            matches!(&result, Err(EditError::Invalid(issues)) if issues.iter().any(|issue| issue.kind == kind && issue.node == Some(node))),
            "{at}: {result:?}"
        );
        assert_eq!(edited, fig, "{at}: a refused edit changed the figure");
    }
}

// Why: the fixed width of bars exists only while the width is fixed, an absolute offset
// only while the offset is in data units, and the edges of cells only while they are
// explicit; a path into a variant that is not set is a stale edit (a width dragged after the
// bars became a fraction of the pitch) and must be refused as such, distinctly from a
// misspelling, so that the overlay drops it.
#[test]
fn a_path_into_an_unset_variant_of_a_bar_width_offset_or_cell_edges_is_an_inactive_variant() {
    let fig = kitchen_sink_figure();
    let grouped = plain_artist(&fig, 0, NodeKind::Bar); // a pitch width, an offset in widths
    let cells = plain_artist(&fig, 10, NodeKind::Cells); // unit rows
    for (node, at, value) in [
        (grouped, "width.constant", Value::Double(0.5)),
        (grouped, "offset.absolute", Value::Double(0.5)),
        (grouped, "base.data", Value::NodeId(NodeId(1000))),
        (cells, "rows.edges", Value::NodeId(NodeId(1000))),
    ] {
        let result = applied(&fig, &tx([set(node, at, value)]));
        assert!(
            matches!(
                result,
                Err(EditError::InactiveVariant { edit: Some(0), .. })
            ),
            "{at}: {result:?}"
        );
    }
}

// Why: hiding an axis and rotating its tick labels are the two display settings an
// occupancy matrix needs, and a user makes them in the property editor; both must be
// settable on each axis independently by the paths the wire schema names, must read back
// as set, and must be undone by the inverse.
#[test]
fn an_axis_is_hidden_and_its_tick_labels_rotated_through_its_properties() {
    let fig = kitchen_sink_figure();
    let axes = fig.axes[0].id; // 2D, every axis visible, x labels at 30 degrees
    let (edited, inverse) = applied(
        &fig,
        &tx([
            set(axes, "y.visible", Value::Bool(false)),
            set(axes, "x.tick_labels.angle_deg", Value::Double(90.0)),
        ]),
    )
    .unwrap();
    assert_eq!(
        edited.get(axes, &path("y.visible")).unwrap(),
        Value::Bool(false)
    );
    assert_eq!(
        edited.get(axes, &path("x.visible")).unwrap(),
        Value::Bool(true)
    );
    assert_eq!(
        edited.get(axes, &path("x.tick_labels.angle_deg")).unwrap(),
        Value::Double(90.0)
    );
    assert_eq!(
        edited.get(axes, &path("y.tick_labels.angle_deg")).unwrap(),
        Value::Double(0.0)
    );
    let mut expected = fig.clone();
    expected.axes[0].y.visible = false;
    expected.axes[0].x.tick_labels.angle_deg = 90.0;
    assert_eq!(edited, expected);
    let (restored, _) = applied(&edited, &inverse).unwrap();
    assert_eq!(restored, fig);

    let result = applied(
        &fig,
        &tx([set(
            axes,
            "x.tick_labels.angle_deg",
            Value::Double(f64::NAN),
        )]),
    );
    assert!(
        matches!(&result, Err(EditError::Invalid(issues)) if issues.iter().any(|issue| issue.kind == IssueKind::InvalidTickLabelAngle)),
        "{result:?}"
    );
}
