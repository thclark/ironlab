//! Persistence of figures as `.fig.json`: round trips, the wire format and schema
//! version compatibility.

mod common;

use std::collections::BTreeMap;

use common::{
    image_variants_figure, kitchen_sink_figure, legend_panel, panel_legend, panel_legend_mut,
    single_line_figure,
};
use ironlab_ir::*;
use proptest::prelude::*;
use serde_json::{Value, json};

const DECAY_FIXTURE: &str = include_str!("fixtures/decay.fig.json");

/// The figure that `fixtures/decay.fig.json` describes, built independently of serde.
fn decay_figure() -> Figure {
    let data = vec![
        DataArray {
            id: NodeId(0),
            name: Some("t (s)".to_owned()),
            array: NdArray::vector(vec![0.0, 1.0, 2.0]),
        },
        DataArray {
            id: NodeId(7),
            name: None,
            array: NdArray::vector(vec![1.0, f64::NAN, 0.135]),
        },
    ];
    Figure {
        schema_version: "0.11.0".to_owned(),
        id: NodeId(1),
        title: Some(Title::new("Decay of $e^{-t}$")),
        size: FigureSize {
            width_mm: 120.0,
            height_mm: 80.0,
        },
        font_set: FontSetId::StixTwo,
        font_size_pt: 9.0,
        embolden: Embolden::Regular,
        background: Colour::WHITE,
        layout: TileLayout::new(1, 1),
        data,
        colour_scales: Vec::new(),
        axes: vec![Axes {
            id: NodeId(2),
            cell: Cell {
                row: 0,
                col: 0,
                row_span: 1,
                col_span: 1,
            },
            projection: Projection::TwoD,
            title: None,
            x: Axis {
                label: Some(Label::new("$t$ (s)")),
                scale: Scale::Linear,
                limits: Limits::Auto,
                reverse: false,
                ticks: Ticks::Step {
                    step: 0.5,
                    origin: 0.0,
                },
                tick_labels: TickLabels::default(),
                grid: GridLines { visible: false },
                visible: true,
                line: AxisLine::default(),
                tick_marks: TickMarks::default(),
                side: AxisSide::Low,
            },
            y: Axis {
                label: None,
                scale: Scale::Log,
                limits: Limits::Manual { min: 0.1, max: 1.0 },
                reverse: true,
                ticks: Ticks::Values(vec![0.1, 0.3, 1.0]),
                tick_labels: TickLabels {
                    text: TickLabelText::Custom {
                        labels: vec![Text::plain("low"), Text::new("$0.3$"), Text::plain("high")],
                    },
                    ..TickLabels::default()
                },
                grid: GridLines { visible: true },
                visible: true,
                line: AxisLine::default(),
                tick_marks: TickMarks::default(),
                side: AxisSide::Low,
            },
            z: Axis::default(),
            aspect: Aspect::Ratio { y: 0.5, z: 2.0 },
            aspect_adjust: AspectAdjust::Limits,
            colourbar: None,
            frame: Frame { visible: true },
            legend: Some(Legend::Inside(InsideLegend {
                visible: true,
                location: LegendLocation::NorthEast,
                frame: Frame { visible: true },
                layout: LegendEntryLayout {
                    columns: LegendEntryColumns::Count(1),
                    order: LegendEntryOrder::ColumnMajor,
                },
                entries: LegendEntries::Auto,
            })),
            artists: vec![Artist::Series(Series {
                id: NodeId(3),
                label: Some(Label::new(Text::plain("decay, $5"))),
                visible: true,
                x: NodeId(0),
                y: NodeId(7),
                z: None,
                line: LineStyle {
                    visible: true,
                    colour: ColourSpec::Rgba {
                        colour: Colour::rgba(0.0, 114.0 / 255.0, 178.0 / 255.0, 204.0 / 255.0),
                    },
                    width_pt: 0.75,
                    dash: DashStyle::DashDot,
                    opacity: 1.0,
                },
                marker: MarkerStyle {
                    visible: true,
                    shape: MarkerShape::TriangleUp,
                    size_pt: 4.0,
                    face: ironlab_ir::FillStyle::hidden(ironlab_ir::ColourSpec::Auto),
                    edge: ironlab_ir::LineStyle {
                        colour: ColourSpec::Auto,
                        ..ironlab_ir::MarkerStyle::default().edge
                    },
                },
                size_pt: None,
                colour: None,
                colour_scale: None,
                x_coords: Coords::Data,
                y_coords: Coords::Data,
                clip: true,
                // The fixture predates the fill of a series, so it reads as unfilled.
                base: None,
                fill: FillStyle {
                    visible: false,
                    opacity: 1.0,
                    ..Series::default().fill
                },
            })],
        }],
        panels: vec![],
        links: vec![],
        provenance: Provenance {
            ironlab_version: "0.1.0".to_owned(),
            typesetter: "latex-rust".to_owned(),
            typesetter_version: "1.0.2".to_owned(),
            fonts: vec!["STIX Two Text".to_owned(), "STIX Two Math".to_owned()],
        },
        parameters: BTreeMap::new(),
        tags: Vec::new(),
        id_allocator: NodeIdAllocator::default(),
    }
}

/// Returns the components of [`SCHEMA_VERSION`], so that the version tests describe
/// versions relative to the supported one and remain meaningful when it changes.
fn supported_version() -> [u64; 3] {
    let parts: Vec<u64> = SCHEMA_VERSION
        .split('.')
        .map(|part| part.parse().expect("SCHEMA_VERSION is major.minor.patch"))
        .collect();
    parts
        .try_into()
        .expect("SCHEMA_VERSION has three components")
}

/// Returns the decay fixture as a JSON value with its schema version replaced.
fn decay_fixture_with_version(version: Value) -> String {
    let mut value: Value = serde_json::from_str(DECAY_FIXTURE).unwrap();
    value["schema_version"] = version;
    value.to_string()
}

// Why: `.fig.json` is the persistence format, so saving and loading must lose nothing,
// for every artist type and every enum variant, including NaN data and hidden artists.
#[test]
fn every_artist_and_enum_variant_survives_a_json_round_trip() {
    let original = kitchen_sink_figure();
    let restored = Figure::from_json(&original.to_json()).expect("own output parses");
    assert_eq!(restored, original);
}

// Why: saving a figure that was just loaded must produce identical text, so that
// version-controlled figure files do not churn when opened and saved again.
#[test]
fn saving_a_loaded_figure_reproduces_the_same_text() {
    let first = kitchen_sink_figure().to_json();
    let second = Figure::from_json(&first).unwrap().to_json();
    assert_eq!(first, second);
}

// Why: a default figure is the starting point of every user figure, so its defaults
// must persist exactly rather than being replaced by different values on load.
#[test]
fn default_figure_survives_a_json_round_trip() {
    let original = Figure::new();
    assert_eq!(Figure::from_json(&original.to_json()).unwrap(), original);
}

// Why: the viewer edits a figure through the IR (zooming a 3D axes changes its view and,
// through a z link, the z limits of another axes; panning a log axes produces arbitrary
// floating-point limits; clicking a legend entry hides an artist), and saving must write
// exactly what is on screen: the reopened figure must be identical, and saving it again
// must not change the file.
#[test]
fn viewer_edits_survive_save_and_reopen() {
    let mut fig = Figure::from_json(&kitchen_sink_figure().to_json()).unwrap();
    let (lines, three, surfaces) = (fig.axes[0].id, fig.axes[4].id, fig.axes[5].id);
    let z_limits = Limits::Manual {
        min: 0.1 + 0.2,
        max: 7.0 / 3.0,
    };
    let x_limits = Limits::Manual {
        min: std::f64::consts::FRAC_1_SQRT_2,
        max: std::f64::consts::PI * 1.0e3,
    };
    let view3d = View3d {
        azimuth_deg: -37.5 + 123.456_789,
        elevation_deg: 89.999_999_999_999_99,
        zoom: 1.0 / 3.0,
        pan_x: -0.1 + 0.2,
        pan_y: 1.0e-17,
    };

    fig.set_limits(three, Dimension::Z, z_limits).unwrap();
    fig.set_limits(lines, Dimension::X, x_limits).unwrap();
    fig.axes_mut(three).unwrap().projection = Projection::ThreeD { view3d };
    let hidden = fig.axes[5].artists[0].id();
    fig.artist_mut(hidden).unwrap().set_visible(false);

    let saved = fig.to_json();
    let reopened = Figure::from_json(&saved).unwrap();
    assert_eq!(reopened, fig);
    assert_eq!(reopened.axes[5].id, surfaces);
    assert_eq!(
        reopened.axes[5].z.limits, z_limits,
        "z link did not propagate"
    );
    assert_eq!(reopened.axes[4].projection, Projection::ThreeD { view3d });
    assert!(!reopened.axes[5].artists[0].visible());
    assert_eq!(reopened.to_json(), saved);
}

fn finite_f64() -> impl Strategy<Value = f64> {
    prop::num::f64::POSITIVE
        | prop::num::f64::NEGATIVE
        | prop::num::f64::NORMAL
        | prop::num::f64::SUBNORMAL
        | prop::num::f64::ZERO
}

proptest! {
    // Why: pan, zoom and rotation produce arbitrary finite values for limits and views,
    // and properties outside the data table do not pass through the array serialiser, so
    // they too must reload bit for bit (including negative zero and subnormals), or a
    // reopened figure would drift from the saved one.
    #[test]
    fn arbitrary_finite_limits_and_views_reload_bit_for_bit(
        min in finite_f64(),
        max in finite_f64(),
        azimuth in finite_f64(),
        zoom in finite_f64(),
        pan in finite_f64(),
        width in finite_f64(),
    ) {
        let (mut fig, _, _) = single_line_figure();
        fig.size.width_mm = width;
        fig.axes[0].x.limits = Limits::Manual { min, max };
        fig.axes[0].projection = Projection::ThreeD {
            view3d: View3d { azimuth_deg: azimuth, elevation_deg: 30.0, zoom, pan_x: pan, pan_y: 0.0 },
        };

        let reopened = Figure::from_json(&fig.to_json()).unwrap();

        let Limits::Manual { min: rmin, max: rmax } = reopened.axes[0].x.limits else {
            panic!("limits changed kind");
        };
        let Projection::ThreeD { view3d } = reopened.axes[0].projection else {
            panic!("projection changed kind");
        };
        let pairs = [
            (min, rmin),
            (max, rmax),
            (azimuth, view3d.azimuth_deg),
            (zoom, view3d.zoom),
            (pan, view3d.pan_x),
            (width, reopened.size.width_mm),
        ];
        for (original, restored) in pairs {
            prop_assert_eq!(original.to_bits(), restored.to_bits());
        }
    }
}

// Why: other tools (future language bindings, hand-written files) produce JSON from the
// documented wire format rather than from our serde output, so a hand-written document
// must load as the intended figure.
#[test]
fn hand_written_document_loads_as_the_described_figure() {
    let loaded = Figure::from_json(DECAY_FIXTURE).expect("fixture is a valid figure");
    assert_eq!(loaded, decay_figure());
}

// Why: our own output must follow the documented wire format exactly (tag names, the
// `box` key, data arrays as a list of nodes with an identifier, a name and an array, the
// `label` of an artist, integer ids, hex colours and null for NaN), not merely be readable
// by ourselves.
#[test]
fn serialised_figure_matches_the_hand_written_wire_format() {
    let written: Value = serde_json::from_str(&decay_figure().to_json()).unwrap();
    let expected: Value = serde_json::from_str(DECAY_FIXTURE).unwrap();
    assert_eq!(written, expected);
}

// Why: a figure that holds an image's pixels must save to `.fig.json` and reopen as the
// same figure: the array of bytes is written in the documented form (an `element` tag
// and integer values) and reloads with its element type, while the float arrays beside
// it are written exactly as before, and saving the reopened figure changes nothing.
#[test]
fn a_figure_with_an_array_of_bytes_survives_a_json_round_trip_in_the_documented_form() {
    let (mut fig, _, _) = single_line_figure();
    let bytes = NdArray::from_shape_u8(vec![2, 2], vec![0, 1, 254, 255]).unwrap();
    fig.data.push(DataArray {
        id: NodeId(9),
        name: None,
        array: bytes.clone(),
    });

    let text = fig.to_json();
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        value["data"][2],
        json!({
            "id": 9,
            "name": null,
            "array": { "shape": [2, 2], "element": "u8", "values": [0, 1, 254, 255] }
        })
    );
    assert_eq!(
        value["data"][0]["array"],
        json!({ "shape": [3], "values": [1.0, 2.0, 3.0] })
    );

    let reopened = Figure::from_json(&text).expect("own output parses");
    assert_eq!(reopened.data[2].array, bytes);
    assert_eq!(reopened, fig);
    assert_eq!(reopened.to_json(), text);
}

// Why: the JSON produced for each tagged enum and unit enum is a public contract, and a
// renamed variant or a changed tagging strategy would silently break existing files.
#[test]
fn enum_variants_use_snake_case_names_and_a_type_tag() {
    let (mut fig, axes, _) = single_line_figure();
    fig.axes[0].projection = Projection::ThreeD {
        view3d: View3d {
            pan_x: 0.25,
            pan_y: -0.5,
            ..View3d::default()
        },
    };
    fig.axes[0].artists.push(Artist::Contour(Contour {
        id: NodeId(90),
        grid: Grid::Curvilinear {
            x: NodeId(0),
            y: NodeId(1),
        },
        levels: Some(Levels::Explicit { values: vec![0.5] }),
        placement: ContourPlacement::AtLevel,
        ..Contour::default()
    }));
    fig.links.push(AxisLink {
        dimension: Dimension::Z,
        axes: vec![axes],
    });
    let value: Value = serde_json::from_str(&fig.to_json()).unwrap();
    let axes_json = &value["axes"][0];

    assert_eq!(
        axes_json["projection"],
        json!({
            "type": "three_d",
            "view3d": { "azimuth_deg": -37.5, "elevation_deg": 30.0, "zoom": 1.0, "pan_x": 0.25, "pan_y": -0.5 }
        })
    );
    let contour = &axes_json["artists"][1];
    assert_eq!(contour["type"], "contour");
    assert_eq!(contour["id"], 90);
    assert_eq!(
        contour["grid"],
        json!({ "type": "curvilinear", "x": 0, "y": 1 })
    );
    assert_eq!(
        contour["levels"],
        json!({ "type": "explicit", "values": [0.5] })
    );
    assert_eq!(contour["placement"], json!({ "type": "at_level" }));
    assert_eq!(contour["line"]["colour"], json!({ "type": "colourmapped" }));
    assert_eq!(value["links"][0]["dimension"], "z");
    assert_eq!(value["font_set"], "stix_two");
}

// Why: the two image kinds, their placement, and the out-of-range policies of the colour
// scales that a scalar image names are part of the schema, and web clients and
// hand-written files produce them from the documented form rather than from serde's
// output, so the form of each (its tag, the names and nesting of its fields, `null` for
// an absent name, range, offset or label, the colour of a fixed colour as a hex string,
// and an opacity or an alpha written only when it is not the default) is a contract that
// a renamed field or a changed tagging would break; and the written form must read back
// as the same figure.
#[test]
fn image_artists_are_written_in_the_documented_json_form() {
    let (mut fig, _, _) = single_line_figure();
    fig.colour_scales.extend([
        ColourScale {
            id: NodeId(20),
            title: None,
            kind: ColourScaleKind::Indexed(IndexedColourScale {
                colours: vec![Colour::BLACK, Colour::WHITE],
                outside: ColourScaleOutOfRange {
                    policy: OutOfRange::Strict,
                    key: Key {
                        visible: false,
                        label: None,
                    },
                },
                ticks: Ticks::Auto,
                tick_labels: TickLabels::default(),
            }),
            non_finite: ColourScaleOutOfRange {
                policy: OutOfRange::Transparent,
                key: Key {
                    visible: false,
                    label: None,
                },
            },
        },
        ColourScale {
            id: NodeId(21),
            title: None,
            kind: ColourScaleKind::Continuous(ContinuousColourScale {
                below: ColourScaleOutOfRange {
                    policy: OutOfRange::Transparent,
                    key: Key {
                        visible: false,
                        label: None,
                    },
                },
                above: ColourScaleOutOfRange {
                    policy: OutOfRange::Clamp,
                    key: Key {
                        visible: true,
                        label: Some(Text::plain("hot")),
                    },
                },
                ..ContinuousColourScale::default()
            }),
            non_finite: ColourScaleOutOfRange {
                policy: OutOfRange::Rgba {
                    colour: Colour::rgba(1.0, 0.0, 0.0, 128.0 / 255.0),
                },
                key: Key {
                    visible: false,
                    label: None,
                },
            },
        },
    ]);
    fig.axes[0].artists.extend([
        Artist::Image(Image {
            id: NodeId(5),
            label: Some(Label::new(Text::plain("photo"))),
            visible: false,
            pixels: NodeId(10),
            placement: ImagePlacement {
                plane: ImagePlane::Xz { y: Some(-2.0) },
                columns: None,
                rows: Some(PixelRange {
                    first: 3.0,
                    last: 0.0,
                }),
            },
            opacity: 0.5,
        }),
        Artist::ScalarImage(ScalarImage {
            id: NodeId(6),
            label: None,
            visible: true,
            values: NodeId(11),
            colour_scale: Some(NodeId(20)),
            placement: ImagePlacement {
                plane: ImagePlane::Yz { x: None },
                columns: None,
                rows: None,
            },
            alpha: Some(NodeId(13)),
            opacity: 1.0,
        }),
        Artist::ScalarImage(ScalarImage {
            id: NodeId(7),
            label: None,
            visible: true,
            values: NodeId(12),
            colour_scale: Some(NodeId(21)),
            placement: ImagePlacement {
                plane: ImagePlane::Xy { z: None },
                columns: Some(PixelRange {
                    first: -1.5,
                    last: 1.5,
                }),
                rows: None,
            },
            alpha: None,
            opacity: 0.0,
        }),
    ]);
    let text = fig.to_json();
    let value: Value = serde_json::from_str(&text).unwrap();
    let artists = &value["axes"][0]["artists"];
    assert_eq!(
        artists[1],
        json!({
            "type": "image",
            "id": 5,
            "label": {"text": {"content": "photo", "interpreter": "none"}},
            "visible": false,
            "pixels": 10,
            "placement": {
                "plane": {"type": "xz", "y": -2.0},
                "columns": null,
                "rows": {"first": 3.0, "last": 0.0}
            },
            "opacity": 0.5
        })
    );
    assert_eq!(
        artists[2],
        json!({
            "type": "scalar_image",
            "id": 6,
            "label": null,
            "visible": true,
            "values": 11,
            "colour_scale": 20,
            "placement": {
                "plane": {"type": "yz", "x": null},
                "columns": null,
                "rows": null
            },
            "alpha": 13
        })
    );
    assert_eq!(
        artists[3],
        json!({
            "type": "scalar_image",
            "id": 7,
            "label": null,
            "visible": true,
            "values": 12,
            "colour_scale": 21,
            "placement": {
                "plane": {"type": "xy", "z": null},
                "columns": {"first": -1.5, "last": 1.5},
                "rows": null
            },
            "opacity": 0.0
        })
    );
    let scales = &value["colour_scales"];
    let category = |policy: Value, shown: bool, label: Value| {
        let mut key = json!({"label": label});
        if shown {
            key["visible"] = json!(true);
        }
        json!({"policy": policy, "key": key})
    };
    assert_eq!(
        scales[0]["kind"]["outside"],
        category(json!({"type": "strict"}), false, Value::Null)
    );
    assert_eq!(
        scales[0]["non_finite"],
        category(json!({"type": "transparent"}), false, Value::Null)
    );
    assert_eq!(
        scales[1]["kind"]["below"],
        category(json!({"type": "transparent"}), false, Value::Null)
    );
    assert_eq!(
        scales[1]["kind"]["above"],
        category(
            json!({"type": "clamp"}),
            true,
            json!({"content": "hot", "interpreter": "none"})
        )
    );
    assert_eq!(
        scales[1]["non_finite"],
        category(
            json!({"type": "rgba", "colour": "#ff000080"}),
            false,
            Value::Null
        )
    );
    assert_eq!(Figure::from_json(&text).expect("own output parses"), fig);
}

// Why: the defaults of the image kinds are what a figure holds when a program sets only
// the pixels or values, so they are as much a contract of the format as the field names
// are: an image is visible and unnamed, it lies on the floor with no offset and its pixel
// centres at 0 to n − 1 (no ranges), it has no alpha and an opacity of 1, which are left
// out of the JSON, and a scalar image names no colour scale. A scale built with defaults
// clamps values below and above its range and paints every non-finite value transparent,
// without keys. A default that drifted (a strict policy, a wall, a hidden or translucent
// image) would change every figure written without those fields.
#[test]
fn image_artists_default_to_visible_unnamed_on_the_floor_with_transparent_policies() {
    let (mut fig, _, _) = single_line_figure();
    fig.colour_scales.push(ColourScale {
        id: NodeId(20),
        ..ColourScale::default()
    });
    fig.axes[0].artists.extend([
        Artist::Image(Image {
            id: NodeId(5),
            pixels: NodeId(10),
            ..Default::default()
        }),
        Artist::ScalarImage(ScalarImage {
            id: NodeId(6),
            values: NodeId(11),
            ..Default::default()
        }),
    ]);
    let value: Value = serde_json::from_str(&fig.to_json()).unwrap();
    let artists = &value["axes"][0]["artists"];
    let placement = json!({
        "plane": {"type": "xy", "z": null},
        "columns": null,
        "rows": null
    });
    assert_eq!(
        artists[1],
        json!({
            "type": "image",
            "id": 5,
            "label": null,
            "visible": true,
            "pixels": 10,
            "placement": placement
        })
    );
    assert_eq!(
        artists[2],
        json!({
            "type": "scalar_image",
            "id": 6,
            "label": null,
            "visible": true,
            "values": 11,
            "colour_scale": null,
            "placement": placement
        })
    );
    let category = |policy: &str| json!({"policy": {"type": policy}, "key": {"label": null}});
    let scale = &value["colour_scales"][0];
    assert_eq!(scale["non_finite"], category("transparent"));
    assert_eq!(scale["kind"]["type"], "continuous");
    assert_eq!(scale["kind"]["below"], category("clamp"));
    assert_eq!(scale["kind"]["above"], category("clamp"));
}

// Why: the kitchen-sink figure places each image kind on some planes with some
// policies, so a variant that serde mishandles elsewhere (an offset of either sign or
// none on each plane, a mirrored or single-pixel range, a policy at a category where the
// kitchen sink uses another) would pass its round trip; every variant at every position
// must reload as itself, and saving the reloaded figure must change nothing.
#[test]
fn every_image_variant_survives_a_json_round_trip() {
    let original = image_variants_figure();
    let text = original.to_json();
    let restored = Figure::from_json(&text).expect("own output parses");
    assert_eq!(restored, original);
    assert_eq!(restored.to_json(), text);
}

// Why: this release renames and restructures the properties of the figure, which a reader of
// the previous release cannot decode. It therefore raises the schema version to 0.11.0. The
// build must declare it and the fixture, which declares 0.11.0, must load. A `.fig.json`
// document of the previous minor release, 0.10.0, must be refused, and the refusal must name
// both versions, so that the user knows which build to use.
#[test]
fn the_build_implements_schema_version_0_11_0_and_refuses_documents_of_0_10_0() {
    assert_eq!(SCHEMA_VERSION, "0.11.0");
    let loaded = Figure::from_json(DECAY_FIXTURE).expect("the fixture declares the version");
    assert_eq!(loaded.schema_version, "0.11.0");
    let error = Figure::from_json(&decay_fixture_with_version(json!("0.10.0")))
        .expect_err("a document of the previous minor version is refused");
    assert!(
        matches!(
            &error,
            IrError::IncompatibleSchemaVersion { found, supported }
                if found == "0.10.0" && *supported == "0.11.0"
        ),
        "{error:?}"
    );
    let message = error.to_string();
    assert!(
        message.contains("0.10.0") && message.contains("0.11.0"),
        "the message must name both versions: {message}"
    );
}

// Why: files from an incompatible schema (different major or minor version) must be
// rejected with a version error rather than misread or reported as malformed JSON.
#[test]
fn incompatible_schema_versions_are_rejected() {
    let [major, minor, patch] = supported_version();
    let mut versions = vec![
        format!("{major}.{}.0", minor + 1),
        format!("{}.{minor}.{patch}", major + 1),
        format!("{}.0.0", major + 1),
    ];
    if minor > 0 {
        versions.push(format!("{major}.{}.9", minor - 1));
    }
    if major > 0 {
        versions.push(format!("{}.{minor}.{patch}", major - 1));
    }
    for version in versions {
        let result = Figure::from_json(&decay_fixture_with_version(json!(version)));
        assert!(
            matches!(result, Err(IrError::IncompatibleSchemaVersion { ref found, .. }) if *found == version),
            "version {version:?} gave {result:?}"
        );
    }
}

// Why: a version check must run before full deserialisation, so that a newer file with
// fields this build does not know is reported as a version problem.
#[test]
fn newer_minor_version_with_unknown_structure_reports_the_version() {
    let [major, minor, _] = supported_version();
    let newer = format!("{major}.{}.0", minor + 8);
    let json = json!({ "schema_version": newer, "id": "not-a-number", "novel": [] });
    let result = Figure::from_json(&json.to_string());
    assert!(
        matches!(result, Err(IrError::IncompatibleSchemaVersion { .. })),
        "{result:?}"
    );
}

// Why: patch releases of the schema are compatible by definition, and in both
// directions: a document of an earlier patch release lacks only properties that this
// build can do without, and a document of a later one carries only properties that this
// build may ignore. Both must load, and each must keep the version that it declares, so
// that saving it again does not claim a compatibility that the document never had.
#[test]
fn an_earlier_or_later_patch_version_is_accepted() {
    let [major, minor, patch] = supported_version();
    for version in [
        format!("{major}.{minor}.0"),
        format!("{major}.{minor}.{}", patch + 42),
    ] {
        let fig = Figure::from_json(&decay_fixture_with_version(json!(version)))
            .expect("patch versions are compatible");
        assert_eq!(fig.schema_version, version);
    }
}

// Why: a version string that is not `major.minor.patch` cannot be checked for
// compatibility and must not be silently accepted.
#[test]
fn malformed_or_missing_schema_version_is_rejected() {
    let [major, minor, patch] = supported_version();
    let malformed = [
        json!(format!("{major}.{minor}")),
        json!(format!("{major}.{minor}.{patch}.0")),
        json!("zero.one.zero"),
        json!(major),
        Value::Null,
    ];
    for version in malformed {
        let result = Figure::from_json(&decay_fixture_with_version(version.clone()));
        assert!(result.is_err(), "version {version} was accepted");
    }
    let mut value: Value = serde_json::from_str(DECAY_FIXTURE).unwrap();
    value.as_object_mut().unwrap().remove("schema_version");
    assert!(Figure::from_json(&value.to_string()).is_err());
}

// Why: a corrupt file must produce an error, not a panic or a partial figure.
#[test]
fn malformed_json_is_a_json_error() {
    let truncated = &DECAY_FIXTURE[..DECAY_FIXTURE.len() / 2];
    assert!(matches!(
        Figure::from_json(truncated),
        Err(IrError::Json(_))
    ));
}

// Why: the forms of a legend, a panel and the sizes of the rows and columns of the tile
// layout are a public contract that web clients and hand-written files produce from the
// schema reference rather than from serde's output, so the tag and `value` of each legend
// form, of a panel's content and of each kind of size, the names of the panel's fields,
// and the omission of empty sizes, of automatic entries and of an empty list of panels
// must stay as documented; and the documented form must read back as the same figure.
#[test]
fn legends_panels_and_layout_weights_are_written_in_the_documented_json_form() {
    let (mut fig, _, _) = single_line_figure();
    let value: Value = serde_json::from_str(&fig.to_json()).unwrap();
    assert_eq!(value["layout"], json!({ "rows": 1, "cols": 1 }));
    assert!(value.get("panels").is_none());
    assert!(value.get("panel_legends").is_none());

    fig.layout = TileLayout {
        row_weights: vec![TrackSize::Weight(1.0), TrackSize::Fit],
        col_weights: vec![],
        ..TileLayout::new(2, 1)
    };
    fig.axes[0].legend = Some(Legend::Panel(NodeId(9)));
    fig.panels.push(legend_panel(
        NodeId(9),
        Cell {
            row: 1,
            ..Cell::default()
        },
    ));
    let value: Value = serde_json::from_str(&fig.to_json()).unwrap();
    assert_eq!(
        value["layout"],
        json!({
            "rows": 2,
            "cols": 1,
            "row_weights": [{ "type": "weight", "weight": 1.0 }, { "type": "fit" }]
        })
    );
    assert_eq!(
        value["axes"][0]["legend"],
        json!({ "type": "panel", "panel": 9 })
    );
    assert_eq!(
        value["panels"],
        json!([{
            "id": 9,
            "cell": { "row": 1, "col": 0, "row_span": 1, "col_span": 1 },
            "location": "centre",
            "title": null,
            "content": {
                "type": "legend",
                "frame": {},
                    "layout": { "columns": { "type": "auto" }, "order": "column_major" }}
        }])
    );
    assert_eq!(Figure::from_json(&value.to_string()).unwrap(), fig);

    fig.axes[0].legend = Some(Legend::Inside(InsideLegend {
        visible: true,
        location: LegendLocation::SouthWest,
        frame: Frame { visible: false },
        layout: LegendEntryLayout {
            columns: LegendEntryColumns::Count(2),
            order: LegendEntryOrder::RowMajor,
        },
        entries: LegendEntries::Auto,
    }));
    let value: Value = serde_json::from_str(&fig.to_json()).unwrap();
    assert_eq!(
        value["axes"][0]["legend"],
        json!({
            "type": "inside",
            "location": "south_west",
                "frame": { "visible": false },
                "layout": { "columns": { "type": "count", "count": 2 }, "order": "row_major" }})
    );
    assert_eq!(Figure::from_json(&value.to_string()).unwrap(), fig);
}

// Why: an explicit list of legend entries is written by hand and by web clients from the
// schema reference, so the adjacently tagged forms of the list and of the content of an
// item, the internally tagged form of a sample (whose fields sit beside its `type`) and
// the `full_row` flag must stay as documented, in an inside legend and in a panel alike.
// The documented form is written out here rather than taken from serde's output, and it
// must read back as the same figure.
#[test]
fn explicit_legend_entries_are_written_in_the_documented_json_form() {
    let (mut fig, _, line) = single_line_figure();
    let orange = Colour::rgb(230.0 / 255.0, 159.0 / 255.0, 0.0);
    let items = vec![
        LegendItem {
            full_row: true,
            ..LegendItem::artist(line)
        },
        LegendItem::custom(
            LegendSample::Line {
                line: LineStyle {
                    visible: true,
                    colour: ColourSpec::Rgba { colour: orange },
                    width_pt: 1.5,
                    dash: DashStyle::Dashed,
                    opacity: 1.0,
                },
                marker: MarkerStyle {
                    visible: true,
                    shape: MarkerShape::Square,
                    size_pt: 4.0,
                    face: ironlab_ir::FillStyle {
                        colour: ColourSpec::Auto,
                        ..ironlab_ir::FillStyle::default()
                    },
                    edge: ironlab_ir::LineStyle {
                        visible: false,
                        ..ironlab_ir::MarkerStyle::default().edge
                    },
                },
            },
            Text::plain("measured"),
        ),
        LegendItem::custom(LegendSample::swatch(orange), Text::new("$x_s$")),
    ];
    let items_json = json!([
        { "content": { "type": "artist", "artist": line.0 }, "full_row": true },
        {
            "content": {
                "type": "custom",
                "label": { "content": "measured", "interpreter": "none" },
                    "sample": {
                        "type": "line",
                        "line": {
                            "colour": { "type": "rgba", "colour": "#e69f00" },
                            "width_pt": 1.5,
                            "dash": "dashed"
                        },
                        "marker": {
                            "shape": "square",
                            "size_pt": 4.0,
                            "face": { "colour": { "type": "auto" } },
                            "edge": {
                                "visible": false,
                                "colour": { "type": "auto" },
                                "width_pt": 0.5,
                                "dash": "solid"
                            }
                        }
                    }},
            "full_row": false
        },
        {
            "content": {
                "type": "custom",
                "label": { "content": "$x_s$", "interpreter": "latex" },
                    "sample": { "type": "swatch", "colour": "#e69f00" }},
            "full_row": false
        }
    ]);

    fig.axes[0].legend = Some(Legend::Inside(InsideLegend {
        entries: LegendEntries::Explicit(items.clone()),
        ..InsideLegend::default()
    }));
    let value: Value = serde_json::from_str(&fig.to_json()).unwrap();
    assert_eq!(
        value["axes"][0]["legend"]["entries"],
        json!({ "type": "explicit", "items": items_json })
    );
    assert_eq!(Figure::from_json(&value.to_string()).unwrap(), fig);

    fig.layout = TileLayout::new(1, 2);
    fig.panels.push(Panel {
        id: NodeId(90),
        cell: Cell {
            col: 1,
            ..Cell::default()
        },
        visible: true,
        location: PanelLocation::Centre,
        title: None,
        content: PanelContent::Legend(PanelLegend {
            entries: LegendEntries::Explicit(items),
            ..PanelLegend::default()
        }),
    });
    let value: Value = serde_json::from_str(&fig.to_json()).unwrap();
    assert_eq!(
        value["panels"][0]["content"]["entries"],
        json!({ "type": "explicit", "items": items_json })
    );
    assert_eq!(Figure::from_json(&value.to_string()).unwrap(), fig);

    // An explicit list of no items is written, because it differs from automatic entries,
    // which are omitted (as the test of the other legend forms checks) and read back as
    // automatic when written out as `{"type": "auto"}`.
    panel_legend_mut(&mut fig.panels[0]).entries = LegendEntries::Explicit(vec![]);
    let mut value: Value = serde_json::from_str(&fig.to_json()).unwrap();
    assert_eq!(
        value["panels"][0]["content"]["entries"],
        json!({ "type": "explicit", "items": [] })
    );
    value["panels"][0]["content"]["entries"] = json!({ "type": "auto" });
    let read = Figure::from_json(&value.to_string()).unwrap();
    assert_eq!(panel_legend(&read.panels[0]).entries, LegendEntries::Auto);
}

// Why: files written before surfaces, images and contours had alpha and opacity, and files
// written by hand or by web clients that leave the defaults out, have none of these properties;
// they must still load, as opaque artists without alpha, rather than be refused as
// incomplete, and a figure that uses the defaults must write them out of the JSON, so
// that such files are unchanged by a load and a save.
#[test]
fn surfaces_images_and_contours_without_alpha_or_opacity_load_as_opaque_and_save_without_them() {
    let (mut fig, _, _) = single_line_figure();
    fig.axes[0].artists.extend([
        Artist::Surface(Surface {
            id: NodeId(5),
            ..Surface::default()
        }),
        Artist::Image(Image {
            id: NodeId(6),
            ..Image::default()
        }),
        Artist::ScalarImage(ScalarImage {
            id: NodeId(7),
            ..ScalarImage::default()
        }),
        Artist::Contour(Contour {
            id: NodeId(9),
            ..Contour::default()
        }),
    ]);
    let text = fig.to_json();
    let value: Value = serde_json::from_str(&text).unwrap();
    for artist in value["axes"][0]["artists"].as_array().unwrap() {
        for key in ["alpha", "opacity", "face_alpha", "edge_alpha"] {
            assert!(
                artist.get(key).is_none(),
                "{key} is written for {}",
                artist["type"]
            );
        }
        for part in ["line", "fill", "face", "edge"] {
            assert!(
                artist
                    .get(part)
                    .is_none_or(|part| part.get("opacity").is_none()),
                "the opacity of the {part} is written for {}",
                artist["type"]
            );
        }
    }
    let restored = Figure::from_json(&text).expect("a file without the properties loads");
    let artists = &restored.axes[0].artists;
    let Artist::Surface(surface) = &artists[1] else {
        panic!("expected a surface, found {:?}", artists[1]);
    };
    assert_eq!(
        (
            surface.face_alpha,
            surface.edge_alpha,
            surface.face.opacity,
            surface.edge.opacity
        ),
        (None, None, 1.0, 1.0)
    );
    let Artist::Image(image) = &artists[2] else {
        panic!("expected an image, found {:?}", artists[2]);
    };
    assert_eq!(image.opacity, 1.0);
    let Artist::ScalarImage(scalar) = &artists[3] else {
        panic!("expected a scalar image, found {:?}", artists[3]);
    };
    assert_eq!((scalar.alpha, scalar.opacity), (None, 1.0));
    let Artist::Contour(contour) = &artists[4] else {
        panic!("expected a contour, found {:?}", artists[4]);
    };
    assert_eq!((contour.line.opacity, contour.fill.opacity), (1.0, 1.0));
    assert_eq!(restored, fig);
}

// Why: the face and edge transparency of a surface are written under their own names, an
// opacity of 0 (a hidden fill, not a default) is written although it is falsy, and one
// array may be named by both alpha properties; a reader that confused the faces with the
// edges, or dropped a zero, would draw a different surface.
#[test]
fn surface_alpha_and_opacities_are_written_in_the_documented_json_form() {
    let (mut fig, _, _) = single_line_figure();
    fig.axes[0].artists.push(Artist::Surface(Surface {
        id: NodeId(5),
        face_alpha: Some(NodeId(9)),
        edge_alpha: Some(NodeId(9)),
        face: FillStyle {
            opacity: 0.0,
            ..Surface::default().face
        },
        edge: LineStyle {
            opacity: 0.25,
            ..Surface::default().edge
        },
        ..Surface::default()
    }));
    let text = fig.to_json();
    let value: Value = serde_json::from_str(&text).unwrap();
    let surface = &value["axes"][0]["artists"][1];
    assert_eq!(surface["face_alpha"], json!(9));
    assert_eq!(surface["edge_alpha"], json!(9));
    assert_eq!(surface["face"]["opacity"], json!(0.0));
    assert_eq!(surface["edge"]["opacity"], json!(0.25));
    assert_eq!(Figure::from_json(&text).expect("own output parses"), fig);
}

// Why: almost every line and fill is drawn and opaque, so a written part leaves out its
// visibility when it is true and its opacity when it is 1, and a file written by hand that
// leaves them out reads as a part that is drawn and opaque. A hidden part and a faded one
// write the property that differs, and a hidden part writes its colour, width and dash all
// the same, so that showing it again draws what was styled.
#[test]
fn the_visibility_and_opacity_of_a_part_are_left_out_at_their_defaults_and_read_when_absent() {
    let line = LineStyle {
        colour: ColourSpec::Colourmapped,
        width_pt: 2.0,
        dash: DashStyle::Dotted,
        ..LineStyle::default()
    };
    let written =
        json!({ "colour": { "type": "colourmapped" }, "width_pt": 2.0, "dash": "dotted" });
    assert_eq!(serde_json::to_value(line).unwrap(), written);
    assert_eq!(
        serde_json::from_value::<LineStyle>(written).unwrap(),
        LineStyle {
            visible: true,
            opacity: 1.0,
            ..line
        }
    );
    let hidden_line = LineStyle {
        visible: false,
        opacity: 0.25,
        ..line
    };
    let written = json!({
        "visible": false,
        "colour": { "type": "colourmapped" },
        "width_pt": 2.0,
        "dash": "dotted",
        "opacity": 0.25
    });
    assert_eq!(serde_json::to_value(hidden_line).unwrap(), written);
    assert_eq!(
        serde_json::from_value::<LineStyle>(written).unwrap(),
        hidden_line
    );

    let fill = FillStyle {
        visible: true,
        colour: ColourSpec::Auto,
        opacity: 1.0,
    };
    let written = json!({ "colour": { "type": "auto" } });
    assert_eq!(serde_json::to_value(fill).unwrap(), written);
    assert_eq!(serde_json::from_value::<FillStyle>(written).unwrap(), fill);
    let hidden = FillStyle {
        visible: false,
        colour: ColourSpec::Rgba {
            colour: Colour::rgb(1.0, 0.0, 0.0),
        },
        opacity: 0.0,
    };
    let written = json!({
        "visible": false,
        "colour": { "type": "rgba", "colour": "#ff0000" },
        "opacity": 0.0
    });
    assert_eq!(serde_json::to_value(hidden).unwrap(), written);
    assert_eq!(
        serde_json::from_value::<FillStyle>(written).unwrap(),
        hidden
    );

    // Protocol Buffers keep the same parts, with a hidden part and an opacity of 0 told
    // apart from properties that are absent.
    for style in [line, hidden_line] {
        let value = ironlab_ir::Value::LineStyle(style);
        let transaction = Transaction {
            edits: vec![Edit::Set {
                node: NodeId(3),
                path: "line".parse().unwrap(),
                value,
            }],
        };
        assert_eq!(
            Transaction::from_protobuf(&transaction.to_protobuf()).unwrap(),
            transaction
        );
        assert_eq!(
            Transaction::from_json(&transaction.to_json()).unwrap(),
            transaction
        );
    }
    for style in [fill, hidden] {
        let transaction = Transaction {
            edits: vec![Edit::Set {
                node: NodeId(3),
                path: "fill".parse().unwrap(),
                value: ironlab_ir::Value::FillStyle(style),
            }],
        };
        assert_eq!(
            Transaction::from_protobuf(&transaction.to_protobuf()).unwrap(),
            transaction
        );
        assert_eq!(
            Transaction::from_json(&transaction.to_json()).unwrap(),
            transaction
        );
    }
}

// Why: the isoline and band opacities of a contour are each written in their own part, and
// an opacity of 0 (hidden bands, not a default) is written although it is falsy; a reader
// that confused the lines with the bands, or dropped a zero, would draw a different
// contour.
#[test]
fn contour_opacities_are_written_in_the_documented_json_form() {
    let (mut fig, _, _) = single_line_figure();
    fig.axes[0].artists.push(Artist::Contour(Contour {
        id: NodeId(5),
        fill: FillStyle {
            visible: true,
            opacity: 0.0,
            ..Contour::default().fill
        },
        line: LineStyle {
            visible: false,
            opacity: 0.25,
            ..Contour::default().line
        },
        ..Contour::default()
    }));
    let text = fig.to_json();
    let value: Value = serde_json::from_str(&text).unwrap();
    let contour = &value["axes"][0]["artists"][1];
    assert_eq!(contour["line"]["opacity"], json!(0.25));
    assert_eq!(contour["fill"]["opacity"], json!(0.0));
    assert_eq!(Figure::from_json(&text).expect("own output parses"), fig);
}
