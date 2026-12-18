//! The choices of a value type: the variants of a tagged value and the values of a plain
//! enumeration, as the property editor offers them in a combo box.

mod common;

use std::collections::BTreeSet;

use common::edits::{nodes, path, representative_figures, sample_values};
use ironlab_ir::*;

/// The value types whose values the property editor offers as a list: the tagged values,
/// whose variants a combo box selects between, and the plain enumerations.
///
/// The list is written by hand so that the tests check [`choices`] against the IR rather
/// than against itself.
const WITH_CHOICES: [ValueType; 48] = [
    ValueType::Projection,
    ValueType::AxisSide,
    ValueType::AngleUnits,
    ValueType::PolarAngle,
    ValueType::Scale,
    ValueType::Limits,
    ValueType::Ticks,
    ValueType::TickLabelText,
    ValueType::Aspect,
    ValueType::AspectAdjust,
    ValueType::TitleAlign,
    ValueType::ColourmapName,
    ValueType::Legend,
    ValueType::LegendLocation,
    ValueType::LegendEntryColumns,
    ValueType::LegendEntryOrder,
    ValueType::PanelLocation,
    ValueType::PanelContent,
    ValueType::ColourbarOrientation,
    ValueType::InsideColourbarSide,
    ValueType::ColourbarTitlePlacement,
    ValueType::ColourSpec,
    ValueType::DashStyle,
    ValueType::MarkerShape,
    ValueType::Coords,
    ValueType::Grid,
    ValueType::Levels,
    ValueType::ContourPlacement,
    ValueType::QuiverScale,
    ValueType::ImagePlane,
    ValueType::OutOfRange,
    ValueType::ColourScaleKind,
    ValueType::Colourmap,
    ValueType::ColourScaleNorm,
    ValueType::ColourScaleLevels,
    ValueType::Interpreter,
    ValueType::FontSetId,
    ValueType::Embolden,
    ValueType::Orientation,
    ValueType::PerBar,
    ValueType::BarWidth,
    ValueType::BarOffset,
    ValueType::Bins,
    ValueType::BinRule,
    ValueType::HistNorm,
    ValueType::StairsData,
    ValueType::StepAt,
    ValueType::CellEdges,
];

/// Every value type, taken from the sample values rather than from the API under test.
fn every_value_type() -> Vec<ValueType> {
    sample_values()
        .iter()
        .filter_map(Value::value_type)
        .collect()
}

fn labels(choices: &[Choice]) -> Vec<&'static str> {
    choices.iter().map(|choice| choice.label).collect()
}

// Why: the property editor writes a chosen value straight into an `Edit::Set` of the
// property it came from, so a choice whose value has another type would be refused as a
// type mismatch at every use.
#[test]
fn every_choice_has_the_type_whose_choices_it_is() {
    for value_type in every_value_type() {
        for choice in choices(value_type, None) {
            assert_eq!(
                choice.value.value_type(),
                Some(value_type),
                "the choice {:?} of {value_type:?} has the wrong type",
                choice.label
            );
        }
    }
}

// Why: a combo box with nothing in it cannot be used, so every type the editor shows as a
// list must offer its variants; and a type that has no variants must offer none, because
// an editor that showed a combo box for a number or a colour would be showing a lie.
#[test]
fn exactly_the_tagged_and_enumerated_types_offer_choices() {
    let expected: BTreeSet<ValueType> = WITH_CHOICES.into_iter().collect();
    for value_type in every_value_type() {
        assert_eq!(
            !choices(value_type, None).is_empty(),
            expected.contains(&value_type),
            "{value_type:?} offers the wrong number of choices"
        );
    }
}

// Why: the editor identifies a choice by its label, in the combo box and in the tests, so
// two choices of one type that share a label would be indistinguishable; and the order
// must not depend on the value being replaced, or the entries of a combo box would jump
// about as the user changes them.
#[test]
fn the_choices_of_a_type_are_distinctly_labelled_and_ordered_the_same_whatever_they_replace() {
    for value_type in WITH_CHOICES {
        let offered = choices(value_type, None);
        let distinct: BTreeSet<&str> = labels(&offered).into_iter().collect();
        assert_eq!(
            distinct.len(),
            offered.len(),
            "the labels of {value_type:?} are not distinct: {:?}",
            labels(&offered)
        );
        assert!(
            distinct.iter().all(|label| !label.is_empty()),
            "{value_type:?} has an empty label"
        );
        for choice in &offered {
            assert_eq!(
                labels(&choices(value_type, Some(&choice.value))),
                labels(&offered),
                "the choices of {value_type:?} are ordered differently when replacing {:?}",
                choice.label
            );
        }
    }
}

// Why: the combo box shows the choice the property currently holds, which it finds by
// asking each choice whether it is the one; a choice that matched another choice's value,
// or failed to match a value of its own variant that carries different contents, would
// show the wrong selection.
#[test]
fn a_choice_matches_every_value_of_its_own_variant_and_no_other() {
    for value_type in WITH_CHOICES {
        let offered = choices(value_type, None);
        for choice in &offered {
            assert!(
                choice.matches(&choice.value),
                "the choice {:?} of {value_type:?} does not match its own value",
                choice.label
            );
            for other in &offered {
                if other.label != choice.label {
                    assert!(
                        !choice.matches(&other.value),
                        "the choice {:?} of {value_type:?} also matches {:?}",
                        choice.label,
                        other.label
                    );
                }
            }
        }
    }
    // A variant whose contents differ from the default of its choice is still that
    // choice: selecting "Manual" while manual limits are shown must not look like a
    // change of variant.
    let manual = choices(ValueType::Limits, None)
        .into_iter()
        .find(|choice| choice.matches(&Value::Limits(Limits::Manual { min: 0.0, max: 1.0 })))
        .expect("manual limits are a choice");
    assert!(manual.matches(&Value::Limits(Limits::Manual {
        min: -50.0,
        max: 50.0
    })));
    assert!(!manual.matches(&Value::Limits(Limits::Auto)));
}

// Why: switching an axis from automatic to manual limits must start from the range the
// user is looking at rather than from an arbitrary one, or every such switch would throw
// the view away; and a grid must keep its coordinate arrays, because they are the only
// arrays that could possibly suit it.
#[test]
fn a_choice_takes_what_it_can_from_the_value_it_replaces() {
    let replacing = |value_type, replaced: Value, label: &str| {
        choices(value_type, Some(&replaced))
            .into_iter()
            .find(|choice| choice.label == label)
            .unwrap_or_else(|| panic!("{value_type:?} offers {label:?}"))
            .value
    };

    let from_manual = replacing(
        ValueType::Limits,
        Value::Limits(Limits::Manual {
            min: -3.0,
            max: 7.5,
        }),
        "Manual",
    );
    assert_eq!(
        from_manual,
        Value::Limits(Limits::Manual {
            min: -3.0,
            max: 7.5
        }),
        "manual limits keep the bounds they replace"
    );

    // Automatic limits hold no bounds, so the documented fallback of 0 to 1 is used.
    for replaced in [None, Some(Value::Limits(Limits::Auto))] {
        let fallback = choices(ValueType::Limits, replaced.as_ref())
            .into_iter()
            .find(|choice| choice.label == "Manual")
            .expect("limits offer manual")
            .value;
        assert_eq!(
            fallback,
            Value::Limits(Limits::Manual { min: 0.0, max: 1.0 })
        );
    }

    // A choice made afresh, with nothing to take from, gives the value that the Rust API
    // would build, so a variant chosen in the viewer and one written in a program start
    // the same.
    let fresh = |value_type, label: &str| {
        choices(value_type, None)
            .into_iter()
            .find(|choice| choice.label == label)
            .unwrap_or_else(|| panic!("{value_type:?} offers {label:?}"))
            .value
    };
    assert_eq!(
        fresh(ValueType::Levels, "Automatic"),
        Value::Levels(Levels::default())
    );
    assert_eq!(
        fresh(ValueType::ContourPlacement, "In one plane"),
        Value::ContourPlacement(ContourPlacement::default())
    );
    assert_eq!(
        fresh(ValueType::Projection, "Three-dimensional"),
        Value::Projection(Projection::ThreeD {
            view3d: View3d::default()
        })
    );

    let curvilinear = replacing(
        ValueType::Grid,
        Value::Grid(Grid::Rectilinear {
            x: NodeId(11),
            y: NodeId(12),
        }),
        "Curvilinear",
    );
    assert_eq!(
        curvilinear,
        Value::Grid(Grid::Curvilinear {
            x: NodeId(11),
            y: NodeId(12)
        }),
        "a grid keeps the coordinate arrays it replaces"
    );

    // An image plane chosen afresh is the default placement's plane, and a policy chosen
    // afresh is the default policy; a fixed colour starts from black, as a fixed colour
    // specification does.
    assert_eq!(
        fresh(ValueType::ImagePlane, "Plane xy"),
        Value::ImagePlane(ImagePlane::default())
    );
    assert_eq!(
        fresh(ValueType::OutOfRange, "Transparent"),
        Value::OutOfRange(OutOfRange::default())
    );
    assert_eq!(
        fresh(ValueType::OutOfRange, "Fixed colour"),
        Value::OutOfRange(OutOfRange::Rgba {
            colour: Colour::BLACK
        })
    );
    // A plane keeps its offset when the choice is the plane the image already lies in,
    // and starts without one when the image moves to another plane, because an offset
    // along the third axis of one plane says nothing about the third axis of another.
    for (plane, label) in [
        (ImagePlane::Xy { z: Some(2.0) }, "Plane xy"),
        (ImagePlane::Xz { y: Some(2.0) }, "Plane xz"),
        (ImagePlane::Yz { x: Some(2.0) }, "Plane yz"),
    ] {
        assert_eq!(
            replacing(ValueType::ImagePlane, Value::ImagePlane(plane), label),
            Value::ImagePlane(plane),
            "{label} keeps the offset of the plane it replaces"
        );
    }
    assert_eq!(
        replacing(
            ValueType::ImagePlane,
            Value::ImagePlane(ImagePlane::Xy { z: Some(2.0) }),
            "Plane xz"
        ),
        Value::ImagePlane(ImagePlane::Xz { y: None })
    );
    // A fixed out-of-range colour keeps the colour it replaces.
    let blue = Colour::rgb(0.0, 114.0 / 255.0, 178.0 / 255.0);
    assert_eq!(
        replacing(
            ValueType::OutOfRange,
            Value::OutOfRange(OutOfRange::Rgba { colour: blue }),
            "Fixed colour"
        ),
        Value::OutOfRange(OutOfRange::Rgba { colour: blue })
    );
}

// Why: the width and the offset of bars each hold a number in every variant but one, and a
// user switching between them in the editor expects to keep the number they set: switching
// a fixed width to a fraction of the pitch, or an offset in widths to one in data units,
// must carry the number over rather than reset it, while a width per bar keeps the array it
// replaces and starts from it again when chosen. Chosen afresh, each variant starts from
// the default the Rust API gives: four fifths of the pitch, no offset, and a base of 0.
#[test]
fn bar_width_offset_and_base_choices_carry_their_number_across_variants() {
    let replacing = |value_type, replaced: Value, label: &str| {
        choices(value_type, Some(&replaced))
            .into_iter()
            .find(|choice| choice.label == label)
            .unwrap_or_else(|| panic!("{value_type:?} offers {label:?}"))
            .value
    };
    let labels_of = |value_type| labels(&choices(value_type, None));
    assert_eq!(
        labels_of(ValueType::BarWidth),
        ["Pitch", "Constant", "Data"],
        "the widths are offered in the order of the IR"
    );
    assert_eq!(labels_of(ValueType::BarOffset), ["Widths", "Absolute"]);

    let width = ValueType::BarWidth;
    assert_eq!(
        replacing(width, Value::BarWidth(BarWidth::Constant(0.6)), "Pitch"),
        Value::BarWidth(BarWidth::Pitch(0.6))
    );
    assert_eq!(
        replacing(width, Value::BarWidth(BarWidth::Pitch(0.25)), "Constant"),
        Value::BarWidth(BarWidth::Constant(0.25))
    );
    assert_eq!(
        replacing(width, Value::BarWidth(BarWidth::Data(NodeId(40))), "Data"),
        Value::BarWidth(BarWidth::Data(NodeId(40)))
    );
    let offset = ValueType::BarOffset;
    assert_eq!(
        replacing(
            offset,
            Value::BarOffset(BarOffset::Widths(-1.0)),
            "Absolute"
        ),
        Value::BarOffset(BarOffset::Absolute(-1.0))
    );
    assert_eq!(
        replacing(offset, Value::BarOffset(BarOffset::Absolute(0.3)), "Widths"),
        Value::BarOffset(BarOffset::Widths(0.3))
    );
    let fresh = |value_type, label: &str| {
        choices(value_type, None)
            .into_iter()
            .find(|choice| choice.label == label)
            .unwrap_or_else(|| panic!("{value_type:?} offers {label:?}"))
            .value
    };
    assert_eq!(fresh(width, "Pitch"), Value::BarWidth(BarWidth::default()));
    assert_eq!(
        fresh(offset, "Widths"),
        Value::BarOffset(BarOffset::default())
    );
    assert_eq!(
        fresh(ValueType::PerBar, "Constant"),
        Value::PerBar(PerBar::default())
    );
}

// Why: every choice is offered to the user as something to click, so each one must either
// be applicable or be refused for a reason the user can act on. The only refusal allowed
// is validation: a choice can be one the figure does not suit (contours at their levels
// need three-dimensional axes, a curvilinear grid needs coordinates of the field's shape,
// and a choice that needs a data array the replaced value does not name refers to data 0,
// which the figure need not have). A choice must never be refused as an unknown path, an
// inactive variant or a type mismatch, because those are faults in the choice itself.
#[test]
fn applying_every_choice_to_a_representative_figure_is_accepted_or_refused_only_by_validation() {
    let mut applied = 0usize;
    for figure in representative_figures() {
        for (node, kind) in nodes(&figure) {
            for property in properties(kind) {
                let Ok(current) = figure.get(node, &property.path) else {
                    continue;
                };
                for choice in choices(property.value_type, Some(&current)) {
                    let transaction = Transaction {
                        edits: vec![Edit::Set {
                            node,
                            path: property.path.clone(),
                            value: choice.value.clone(),
                        }],
                    };
                    applied += 1;
                    let mut copy = figure.clone();
                    match copy.apply(&transaction) {
                        Ok(_) | Err(EditError::Invalid(_)) => {}
                        Err(other) => panic!(
                            "the choice {:?} of {} on {node} was refused by {other:?}",
                            choice.label, property.path
                        ),
                    }
                }
            }
        }
    }
    assert!(
        applied > 100,
        "the representative figures exercised only {applied} choices"
    );
}

// Why: the choices of a tagged value are the only way the editor can switch variant, so
// every variant of every tagged value must be offered; a missing one would make a variant
// unreachable from the viewer.
#[test]
fn the_choices_of_a_tagged_value_cover_every_variant_it_has() {
    let covered = |value_type, values: Vec<Value>| {
        let offered = choices(value_type, None);
        for value in values {
            assert!(
                offered.iter().any(|choice| choice.matches(&value)),
                "no choice of {value_type:?} matches {value:?}"
            );
        }
    };
    covered(
        ValueType::Projection,
        vec![
            Value::Projection(Projection::TwoD),
            Value::Projection(Projection::ThreeD {
                view3d: View3d::default(),
            }),
            Value::Projection(Projection::Polar {
                polar: PolarView::default(),
            }),
            Value::Projection(Projection::Cylindrical {
                view3d: View3d::default(),
                polar: PolarView::default(),
            }),
            Value::Projection(Projection::Spherical {
                view3d: View3d::default(),
                spherical: SphericalView::default(),
            }),
        ],
    );
    covered(
        ValueType::AngleUnits,
        vec![
            Value::AngleUnits(AngleUnits::Degrees),
            Value::AngleUnits(AngleUnits::Radians),
            Value::AngleUnits(AngleUnits::PerTurn(12.0)),
        ],
    );
    covered(
        ValueType::PolarAngle,
        vec![
            Value::PolarAngle(PolarAngle::Elevation),
            Value::PolarAngle(PolarAngle::Inclination),
        ],
    );
    covered(
        ValueType::AxisSide,
        [AxisSide::Low, AxisSide::Centre, AxisSide::High]
            .map(Value::AxisSide)
            .to_vec(),
    );
    covered(
        ValueType::PerBar,
        vec![
            Value::PerBar(PerBar::Constant(2.0)),
            Value::PerBar(PerBar::Data(NodeId(3))),
        ],
    );
    covered(
        ValueType::BarWidth,
        vec![
            Value::BarWidth(BarWidth::Pitch(0.5)),
            Value::BarWidth(BarWidth::Constant(2.0)),
            Value::BarWidth(BarWidth::Data(NodeId(3))),
        ],
    );
    covered(
        ValueType::BarOffset,
        vec![
            Value::BarOffset(BarOffset::Widths(-1.0)),
            Value::BarOffset(BarOffset::Absolute(0.25)),
        ],
    );
    covered(
        ValueType::Bins,
        vec![
            Value::Bins(Bins::Count(5)),
            Value::Bins(Bins::Width(0.5)),
            Value::Bins(Bins::Edges(vec![0.0, 1.0])),
            Value::Bins(Bins::Rule(BinRule::Scott)),
        ],
    );
    covered(
        ValueType::BinRule,
        [
            BinRule::Auto,
            BinRule::Sturges,
            BinRule::Scott,
            BinRule::FreedmanDiaconis,
            BinRule::Sqrt,
            BinRule::Integers,
        ]
        .map(Value::BinRule)
        .to_vec(),
    );
    covered(
        ValueType::HistNorm,
        [
            HistNorm::Count,
            HistNorm::Probability,
            HistNorm::Percentage,
            HistNorm::CountDensity,
            HistNorm::Density,
            HistNorm::CumulativeCount,
            HistNorm::Cdf,
        ]
        .map(Value::HistNorm)
        .to_vec(),
    );
    covered(
        ValueType::Limits,
        vec![
            Value::Limits(Limits::Auto),
            Value::Limits(Limits::Manual { min: 0.0, max: 1.0 }),
        ],
    );
    covered(
        ValueType::Ticks,
        vec![
            Value::Ticks(Ticks::Auto),
            Value::Ticks(Ticks::Step {
                step: 0.5,
                origin: 0.25,
            }),
            Value::Ticks(Ticks::Values(vec![1.0, 2.0])),
        ],
    );
    covered(
        ValueType::TickLabelText,
        vec![
            Value::TickLabelText(TickLabelText::Auto),
            Value::TickLabelText(TickLabelText::Custom {
                labels: vec![Text::plain("a")],
            }),
        ],
    );
    covered(
        ValueType::ColourSpec,
        vec![
            Value::ColourSpec(ColourSpec::Auto),
            Value::ColourSpec(ColourSpec::Rgba {
                colour: Colour::BLACK,
            }),
            Value::ColourSpec(ColourSpec::Colourmapped),
        ],
    );
    covered(
        ValueType::Grid,
        vec![
            Value::Grid(Grid::Rectilinear {
                x: NodeId(0),
                y: NodeId(1),
            }),
            Value::Grid(Grid::Curvilinear {
                x: NodeId(0),
                y: NodeId(1),
            }),
        ],
    );
    covered(
        ValueType::Levels,
        vec![
            Value::Levels(Levels::Auto { count: 10 }),
            Value::Levels(Levels::Explicit {
                values: vec![1.0, 2.0],
            }),
        ],
    );
    covered(
        ValueType::ContourPlacement,
        vec![
            Value::ContourPlacement(ContourPlacement::Plane { z: None }),
            Value::ContourPlacement(ContourPlacement::AtLevel),
        ],
    );
    covered(
        ValueType::QuiverScale,
        vec![
            Value::QuiverScale(QuiverScale::Auto),
            Value::QuiverScale(QuiverScale::Factor { value: 1.0 }),
            Value::QuiverScale(QuiverScale::Off),
        ],
    );
    covered(
        ValueType::ImagePlane,
        vec![
            Value::ImagePlane(ImagePlane::Xy { z: None }),
            Value::ImagePlane(ImagePlane::Xz { y: Some(1.0) }),
            Value::ImagePlane(ImagePlane::Yz { x: Some(-1.0) }),
        ],
    );
    covered(
        ValueType::OutOfRange,
        vec![
            Value::OutOfRange(OutOfRange::Strict),
            Value::OutOfRange(OutOfRange::Transparent),
            Value::OutOfRange(OutOfRange::Clamp),
            Value::OutOfRange(OutOfRange::Rgba {
                colour: Colour::WHITE,
            }),
        ],
    );
    covered(
        ValueType::ColourScaleKind,
        vec![
            Value::ColourScaleKind(ColourScaleKind::Continuous(ContinuousColourScale::default())),
            Value::ColourScaleKind(ColourScaleKind::Discrete(DiscreteColourScale::default())),
            Value::ColourScaleKind(ColourScaleKind::Indexed(IndexedColourScale::default())),
            Value::ColourScaleKind(ColourScaleKind::Categorical(
                CategoricalColourScale::default(),
            )),
        ],
    );
    covered(
        ValueType::Colourmap,
        vec![
            Value::Colourmap(Colourmap::Named {
                name: ColourmapName::Magma,
                reverse: true,
            }),
            Value::Colourmap(Colourmap::Listed {
                colours: vec![Colour::BLACK, Colour::WHITE],
            }),
        ],
    );
    covered(
        ValueType::ColourScaleLevels,
        vec![
            Value::ColourScaleLevels(ColourScaleLevels::Auto {
                count: 3,
                limits: Limits::Auto,
            }),
            Value::ColourScaleLevels(ColourScaleLevels::Explicit {
                values: vec![0.0, 1.0],
            }),
        ],
    );
    covered(
        ValueType::ColourScaleNorm,
        vec![
            Value::ColourScaleNorm(ColourScaleNorm::Linear),
            Value::ColourScaleNorm(ColourScaleNorm::Log),
        ],
    );
    covered(
        ValueType::Scale,
        vec![Value::Scale(Scale::Linear), Value::Scale(Scale::Log)],
    );
    covered(
        ValueType::Interpreter,
        vec![
            Value::Interpreter(Interpreter::Latex),
            Value::Interpreter(Interpreter::None),
        ],
    );
    covered(
        ValueType::ColourmapName,
        vec![
            Value::ColourmapName(ColourmapName::Viridis),
            Value::ColourmapName(ColourmapName::Cividis),
            Value::ColourmapName(ColourmapName::Magma),
            Value::ColourmapName(ColourmapName::Inferno),
            Value::ColourmapName(ColourmapName::Plasma),
            Value::ColourmapName(ColourmapName::Coolwarm),
            Value::ColourmapName(ColourmapName::Grey),
        ],
    );
    covered(
        ValueType::LegendLocation,
        vec![
            Value::LegendLocation(LegendLocation::NorthEast),
            Value::LegendLocation(LegendLocation::NorthWest),
            Value::LegendLocation(LegendLocation::SouthEast),
            Value::LegendLocation(LegendLocation::SouthWest),
            Value::LegendLocation(LegendLocation::North),
            Value::LegendLocation(LegendLocation::South),
            Value::LegendLocation(LegendLocation::East),
            Value::LegendLocation(LegendLocation::West),
            Value::LegendLocation(LegendLocation::Centre),
            Value::LegendLocation(LegendLocation::Best),
        ],
    );
    // A panel's location has no `Best`, because a cell holds nothing for its content to
    // avoid.
    covered(
        ValueType::PanelLocation,
        vec![
            Value::PanelLocation(PanelLocation::Centre),
            Value::PanelLocation(PanelLocation::North),
            Value::PanelLocation(PanelLocation::South),
            Value::PanelLocation(PanelLocation::East),
            Value::PanelLocation(PanelLocation::West),
            Value::PanelLocation(PanelLocation::NorthEast),
            Value::PanelLocation(PanelLocation::NorthWest),
            Value::PanelLocation(PanelLocation::SouthEast),
            Value::PanelLocation(PanelLocation::SouthWest),
        ],
    );
    // A panel holds a legend or a colourbar.
    covered(
        ValueType::PanelContent,
        vec![
            Value::PanelContent(PanelContent::Legend(PanelLegend::default())),
            Value::PanelContent(PanelContent::Colourbar(PanelColourbar {
                colour_scale: NodeId(7),
                orientation: ColourbarOrientation::Horizontal,
                ..PanelColourbar::default()
            })),
        ],
    );
    covered(
        ValueType::ColourbarOrientation,
        vec![
            Value::ColourbarOrientation(ColourbarOrientation::Vertical),
            Value::ColourbarOrientation(ColourbarOrientation::Horizontal),
        ],
    );
    covered(
        ValueType::ColourbarTitlePlacement,
        vec![
            Value::ColourbarTitlePlacement(ColourbarTitlePlacement::Along),
            Value::ColourbarTitlePlacement(ColourbarTitlePlacement::Above),
        ],
    );
    covered(
        ValueType::InsideColourbarSide,
        vec![
            Value::InsideColourbarSide(InsideColourbarSide::South),
            Value::InsideColourbarSide(InsideColourbarSide::North),
            Value::InsideColourbarSide(InsideColourbarSide::East),
            Value::InsideColourbarSide(InsideColourbarSide::West),
        ],
    );
    covered(
        ValueType::Legend,
        vec![
            Value::Legend(Legend::Inside(InsideLegend::default())),
            Value::Legend(Legend::Panel(NodeId(7))),
        ],
    );
    covered(
        ValueType::LegendEntryColumns,
        vec![
            Value::LegendEntryColumns(LegendEntryColumns::Auto),
            Value::LegendEntryColumns(LegendEntryColumns::Count(5)),
        ],
    );
    covered(
        ValueType::LegendEntryOrder,
        vec![
            Value::LegendEntryOrder(LegendEntryOrder::ColumnMajor),
            Value::LegendEntryOrder(LegendEntryOrder::RowMajor),
        ],
    );
    covered(
        ValueType::MarkerShape,
        vec![
            Value::MarkerShape(MarkerShape::Circle),
            Value::MarkerShape(MarkerShape::Square),
            Value::MarkerShape(MarkerShape::Diamond),
            Value::MarkerShape(MarkerShape::TriangleUp),
            Value::MarkerShape(MarkerShape::TriangleDown),
            Value::MarkerShape(MarkerShape::Plus),
            Value::MarkerShape(MarkerShape::Cross),
            Value::MarkerShape(MarkerShape::Point),
            Value::MarkerShape(MarkerShape::VLine),
            Value::MarkerShape(MarkerShape::HLine),
        ],
    );
    covered(
        ValueType::Coords,
        vec![
            Value::Coords(Coords::Data),
            Value::Coords(Coords::AxesFraction),
        ],
    );
    covered(
        ValueType::DashStyle,
        vec![
            Value::DashStyle(DashStyle::Solid),
            Value::DashStyle(DashStyle::Dashed),
            Value::DashStyle(DashStyle::Dotted),
            Value::DashStyle(DashStyle::DashDot),
        ],
    );
    covered(
        ValueType::FontSetId,
        vec![Value::FontSetId(FontSetId::StixTwo)],
    );
    covered(
        ValueType::Embolden,
        vec![
            Value::Embolden(Embolden::Regular),
            Value::Embolden(Embolden::Medium),
            Value::Embolden(Embolden::Semibold),
        ],
    );
}

// ---------------------------------------------------------------------------------
// The choices of one property of one node, and whether each is available there
// ---------------------------------------------------------------------------------

/// The paths at which the scene compiler looks a colour up through a colour scale, when
/// the artist names one, written by hand per kind of node so that the test checks
/// [`property_choices`] against the behaviour of the compiler rather than against itself.
///
/// Each isoline of a contour is coloured by its own level, each face of a surface by its
/// colour data or by its height, a series with colour data colours its line by it
/// and, when the data holds one value per point, its markers too, and bars with colour
/// data colour each face and each outline by the value of its bar. Nowhere else does the
/// IR hold a value to look a colour up by: the compiler paints a colourmapped quiver, or a
/// colourmapped colour of a series without colour data, in the middle colour of viridis,
/// and stairs have no colour data at all.
fn colourmap_indexed(figure: &Figure, node: NodeId, kind: NodeKind) -> Vec<&'static str> {
    match kind {
        NodeKind::Contour => vec!["line.colour", "fill.colour"],
        NodeKind::Surface => vec!["face.colour", "edge.colour"],
        // The face of each cell takes the colour of its value, and its outline that of its cell.
        NodeKind::Cells => vec!["face.colour", "edge.colour"],
        NodeKind::Bar => match figure.artist(node) {
            Some((_, Artist::Bar(bar))) if bar.colour.is_some() => {
                vec!["face.colour", "edge.colour"]
            }
            _ => vec![],
        },
        NodeKind::Series => {
            let Some((_, Artist::Series(series))) = figure.artist(node) else {
                return vec![];
            };
            let length = |id: NodeId| {
                figure
                    .data
                    .iter()
                    .find(|data| data.id == id)
                    .map(|data| data.array.len())
            };
            match series.colour {
                None => vec![],
                Some(colours) if length(colours) == length(series.x) => {
                    vec!["line.colour", "marker.face.colour", "marker.edge.colour"]
                }
                Some(_) => vec!["line.colour"],
            }
        }
        _ => vec![],
    }
}

/// Every property of a kind of node whose value is a colour specification.
fn colour_spec_paths(kind: NodeKind) -> Vec<String> {
    properties(kind)
        .into_iter()
        .filter(|property| property.value_type == ValueType::ColourSpec)
        .map(|property| property.path.to_string())
        .collect()
}

// Why: a choice that is simply removed from a combo box tells the user nothing, and a
// value the IR has is then invisible from the viewer. Every choice of the type must be
// listed at every property, in the order the type offers them, so that what is offered
// differs from what can be taken only by the mark each choice carries.
#[test]
fn every_choice_of_a_property_is_listed_whether_or_not_it_is_available() {
    let mut checked = 0usize;
    for figure in representative_figures() {
        for (node, kind) in nodes(&figure) {
            for property in properties(kind) {
                let Ok(value) = figure.get(node, &property.path) else {
                    continue;
                };
                let all = choices(property.value_type, Some(&value));
                let offered = property_choices(&figure, node, &property.path);
                assert_eq!(
                    labels(&offered),
                    labels(&all),
                    "{kind:?} lists the wrong choices at {}",
                    property.path
                );
                assert_eq!(
                    offered
                        .iter()
                        .map(|choice| choice.value.clone())
                        .collect::<Vec<Value>>(),
                    all.iter()
                        .map(|choice| choice.value.clone())
                        .collect::<Vec<Value>>(),
                    "{kind:?} lists the wrong values at {}",
                    property.path
                );
                checked += offered.len();
            }
        }
    }
    assert!(
        checked > 100,
        "the representative figures listed only {checked} choices"
    );
}

// Why: a colourmapped colour promises that the plot is coloured by its data, and the scene
// compiler can keep that promise only where the IR gives it a value to look the colour up
// by and the artist names a colour scale to look it up in. Marking it available where it
// is not would deliver a flat colour with no explanation; marking it unavailable where it
// works would make a surface uncolourable.
#[test]
fn a_colourmapped_colour_is_available_exactly_where_the_ir_indexes_the_colourmap() {
    let mut figures = representative_figures();
    // A copy in which no artist names a scale, where nothing can be colourmapped.
    let mut unscaled = figures[0].clone();
    for artist in unscaled
        .axes
        .iter_mut()
        .flat_map(|axes| axes.artists.iter_mut())
    {
        match artist {
            Artist::Contour(a) => a.colour_scale = None,
            Artist::Surface(a) => a.colour_scale = None,
            Artist::Series(a) => a.colour_scale = None,
            Artist::ScalarImage(a) => a.colour_scale = None,
            Artist::Cells(a) => a.colour_scale = None,
            Artist::Bar(a) => a.colour_scale = None,
            Artist::Quiver(_) | Artist::Image(_) | Artist::Stairs(_) => {}
        }
    }
    figures.push(unscaled);
    for figure in figures {
        for (node, kind) in nodes(&figure) {
            let names_a_scale = figure
                .artist(node)
                .and_then(|(_, artist)| match artist {
                    Artist::Contour(a) => a.colour_scale,
                    Artist::Surface(a) => a.colour_scale,
                    Artist::Series(a) => a.colour_scale,
                    Artist::Cells(a) => a.colour_scale,
                    Artist::Bar(a) => a.colour_scale,
                    _ => None,
                })
                .is_some_and(|scale| figure.colour_scales.iter().any(|s| s.id == scale));
            let indexed = colourmap_indexed(&figure, node, kind);
            let paths = colour_spec_paths(kind);
            assert!(
                indexed
                    .iter()
                    .all(|path| paths.contains(&(*path).to_owned())),
                "{kind:?} has no colour specification at {indexed:?}, only {paths:?}"
            );
            for path in paths {
                let at = path.parse().expect("a registry path is a property path");
                let offered = property_choices(&figure, node, &at);
                if offered.is_empty() {
                    continue; // The property is not reachable in this figure.
                }
                let colourmapped = offered
                    .iter()
                    .find(|choice| choice.label == "Colourmapped")
                    .unwrap_or_else(|| panic!("{kind:?} lists no colourmapped colour at {path}"));
                assert_eq!(
                    colourmapped.available(),
                    names_a_scale && indexed.contains(&path.as_str()),
                    "{kind:?} marks the colourmapped colour at {path} wrongly: {:?}",
                    colourmapped.unavailable
                );
            }
        }
    }
}

// Why: a disabled entry the user cannot act on is worse than no entry at all unless it
// says what would make it available, and a reason on a choice that can be taken would
// warn about nothing. Every unavailable choice must therefore carry a sentence, and every
// available one must carry none.
#[test]
fn an_unavailable_choice_carries_a_reason_and_an_available_one_carries_none() {
    let mut reasons = 0usize;
    for figure in representative_figures() {
        for (node, kind) in nodes(&figure) {
            for property in properties(kind) {
                for choice in property_choices(&figure, node, &property.path) {
                    match choice.unavailable {
                        None => assert!(
                            choice.available(),
                            "{kind:?} calls {:?} at {} unavailable with no reason",
                            choice.label,
                            property.path
                        ),
                        Some(reason) => {
                            reasons += 1;
                            assert!(
                                !choice.available(),
                                "{kind:?} gives {:?} at {} a reason it does not need",
                                choice.label,
                                property.path
                            );
                            assert!(
                                reason.len() > 40
                                    && reason.ends_with('.')
                                    && reason.starts_with(|first: char| first.is_uppercase()),
                                "the reason for {:?} at {} is not a sentence: {reason:?}",
                                choice.label,
                                property.path
                            );
                        }
                    }
                }
            }
        }
    }
    assert!(
        reasons > 0,
        "the representative figures have unavailable choices to check"
    );
}

// Why: validation refuses a fixed colour on the bands of a contour and on the faces of cells,
// so the editor must show that choice disabled there, with a reason that says where the
// colours come from, rather than let the user pick it and have the edit refused; every other
// colour of those artists, and the faces and fills of every other artist, keep the choice.
#[test]
fn a_fixed_colour_is_unavailable_exactly_where_the_colours_come_from_the_scale_alone() {
    let mut refused = BTreeSet::new();
    for figure in representative_figures() {
        for (node, kind) in nodes(&figure) {
            for at in colour_spec_paths(kind) {
                let offered = property_choices(&figure, node, &at.parse().unwrap());
                let Some(fixed) = offered.iter().find(|choice| choice.label == "Fixed colour")
                else {
                    continue; // The property is not reachable in this figure.
                };
                let from_the_scale = matches!(
                    (kind, at.as_str()),
                    (NodeKind::Contour, "fill.colour") | (NodeKind::Cells, "face.colour")
                );
                assert_eq!(
                    fixed.available(),
                    !from_the_scale,
                    "{kind:?} marks the fixed colour at {at} wrongly: {:?}",
                    fixed.unavailable
                );
                if let Some(reason) = fixed.unavailable {
                    assert!(
                        reason.contains("colour scale") && reason.ends_with('.'),
                        "{kind:?} gives no usable reason at {at}: {reason}"
                    );
                    refused.insert((kind, at));
                }
            }
        }
    }
    assert_eq!(
        refused,
        BTreeSet::from([
            (NodeKind::Contour, "fill.colour".to_owned()),
            (NodeKind::Cells, "face.colour".to_owned()),
        ])
    );
}

// Why: the reason is the only thing a user has to go on when a choice is shown disabled,
// so it must name what the property lacks and where the same choice does work. A reason
// that named neither would leave the user stuck in front of a value they can see but
// cannot pick.
#[test]
fn the_reason_names_what_the_property_lacks_and_where_the_colourmap_can_be_used() {
    let figure = representative_figures().remove(0);
    let line = nodes(&figure)
        .into_iter()
        .find(|&(node, kind)| {
            kind == NodeKind::Series
                && matches!(
                    figure.artist(node),
                    Some((_, Artist::Series(series))) if series.colour.is_none()
                )
        })
        .map(|(node, _)| node)
        .expect("a representative figure has a series without colour data");

    let reason_at = |figure: &Figure, node: NodeId, at: &str| {
        property_choices(figure, node, &at.parse().unwrap())
            .into_iter()
            .find(|choice| choice.label == "Colourmapped")
            .unwrap_or_else(|| panic!("{at} lists the colourmapped colour"))
            .unavailable
            .unwrap_or_else(|| panic!("{at} cannot be colourmapped"))
    };
    for at in ["line.colour", "marker.face.colour"] {
        let reason = reason_at(&figure, line, at);
        assert!(
            reason.starts_with("This series has no colour data, so it provides no value to look"),
            "the reason at {at} must say what the series lacks: {reason}"
        );
        for available in [
            "surface",
            "isolines of a contour",
            "series with colour data",
        ] {
            assert!(
                reason.contains(available),
                "the reason at {at} must send the user to {available:?}: {reason}"
            );
        }
    }

    // A marker of a series coloured per segment has no value at its point.
    let mut b = common::FigureBuilder::new();
    let axes = b.axes2d(0, 0);
    let x = b.vector(&[0.0, 1.0, 2.0]);
    let colours = b.vector(&[0.0, 1.0]);
    let scale = b.colour_scale(ColourScaleKind::default());
    let id = b.node();
    b.push(
        axes,
        Artist::Series(Series {
            id,
            x,
            y: x,
            colour: Some(colours),
            colour_scale: Some(scale),
            marker: MarkerStyle {
                visible: true,
                shape: MarkerShape::Circle,
                ..MarkerStyle::default()
            },
            ..Series::default()
        }),
    );
    let segmented = b.build();
    let marker = reason_at(&segmented, id, "marker.edge.colour");
    assert!(
        marker.contains("one value per segment") && marker.contains("one value per point"),
        "a marker's reason must say that its point has no value, and what would give it one: {marker}"
    );
}

// Why: clamping paints a value in the nearest end colour of its scale, which a value
// below or above the range, or outside the entries, has and a non-finite value has not, so
// offering it at the non-finite category would offer a policy that paints nothing. It must
// be listed there like every other choice, disabled, and stay available at the categories
// where it means something, on every kind of scale; and every other policy must be
// available at every category, because each of them paints something everywhere.
#[test]
fn clamping_is_unavailable_at_the_non_finite_category_and_available_below_and_above() {
    let mut checked = 0usize;
    let mut kinds_seen = std::collections::BTreeSet::new();
    for figure in representative_figures() {
        for scale in &figure.colour_scales {
            let (kind, own): (&str, &[&str]) = match &scale.kind {
                ColourScaleKind::Continuous(_) => ("continuous", &["below", "above"]),
                ColourScaleKind::Discrete(_) => ("discrete", &["below", "above"]),
                ColourScaleKind::Indexed(_) => ("indexed", &["outside"]),
                ColourScaleKind::Categorical(_) => ("categorical", &["outside"]),
            };
            kinds_seen.insert(kind);
            let categories = own
                .iter()
                .map(|category| format!("kind.{kind}.{category}.policy"))
                .chain(["non_finite.policy".to_owned()]);
            for category in categories {
                let offered = property_choices(&figure, scale.id, &path(&category));
                assert_eq!(
                    labels(&offered),
                    labels(&choices(ValueType::OutOfRange, None)),
                    "a {kind} scale offers the wrong policies at {category}"
                );
                for choice in &offered {
                    let expected = !(choice.label == "Clamp" && category == "non_finite.policy");
                    assert_eq!(
                        choice.available(),
                        expected,
                        "a {kind} scale marks {:?} at {category} wrongly: {:?}",
                        choice.label,
                        choice.unavailable
                    );
                }
                checked += 1;
            }
        }
    }
    assert_eq!(
        kinds_seen.len(),
        4,
        "the representative figures hold every kind of scale: {kinds_seen:?}"
    );
    assert!(checked >= 12, "only {checked} categories were checked");
}

// Why: the reason is the only thing a user has to go on when a choice is shown disabled,
// so it must say what a non-finite value lacks (a nearest end of the scale) and where
// clamping does work (the categories below and above the range), or the user would be
// left in front of a policy they can see but cannot pick.
#[test]
fn the_reason_clamping_is_unavailable_names_what_a_non_finite_value_lacks_and_where_it_works() {
    let figure = representative_figures().remove(0);
    let (scale, _) = nodes(&figure)
        .into_iter()
        .find(|(_, kind)| *kind == NodeKind::ColourScale)
        .expect("a representative figure has a colour scale");
    let reason = property_choices(&figure, scale, &path("non_finite.policy"))
        .into_iter()
        .find(|choice| choice.label == "Clamp")
        .expect("a scale lists clamping for non-finite values")
        .unavailable
        .expect("clamping cannot be taken for non-finite values");
    assert!(
        reason.contains("non-finite") && reason.contains("nearest end"),
        "the reason must say what a non-finite value lacks: {reason}"
    );
    assert!(
        reason.contains("below") && reason.contains("above"),
        "the reason must send the user to the categories where clamping works: {reason}"
    );
}

// Why: a series coloured from data is the supported way to colour a line and markers by
// value (#19, #44), so marking the colourmapped colour unavailable where the IR has no
// value must not touch a series that has one, or the series would appear to have lost
// data colouring altogether.
#[test]
fn a_series_with_colour_data_offers_a_colourmapped_line_and_markers() {
    let mut checked = 0;
    for figure in representative_figures() {
        for (node, kind) in nodes(&figure) {
            let Some((_, Artist::Series(series))) = figure.artist(node) else {
                continue;
            };
            assert_eq!(kind, NodeKind::Series);
            if series.colour.is_none() || series.colour_scale.is_none() {
                continue;
            }
            for at in ["line.colour", "marker.face.colour", "marker.edge.colour"] {
                let offered = property_choices(&figure, node, &at.parse().unwrap());
                let colourmapped = offered
                    .iter()
                    .find(|choice| choice.label == "Colourmapped")
                    .unwrap_or_else(|| panic!("{at} lists the colourmapped colour"));
                assert!(
                    colourmapped.available(),
                    "a series coloured by data lost the colourmapped colour at {at}: {:?}",
                    colourmapped.unavailable
                );
                checked += 1;
            }
        }
    }
    assert!(
        checked > 0,
        "the representative figures hold a series coloured by data"
    );
}

// Why: the property editor asks for the choices of whatever it is showing, which a
// reconciliation or a stale frame can leave pointing at a node that has gone or a
// property that is no longer reachable; answering with a list would offer a change that
// cannot be made, so the answer must be no choices at all.
#[test]
fn a_node_or_a_path_that_the_figure_does_not_have_offers_no_choices() {
    let figure = representative_figures().remove(0);
    let axes = figure
        .axes
        .first()
        .expect("a representative figure has axes");
    let limits: PropertyPath = "x.limits".parse().unwrap();
    assert!(
        !property_choices(&figure, axes.id, &limits).is_empty(),
        "precondition: limits offer choices"
    );
    assert!(property_choices(&figure, NodeId(u64::MAX), &limits).is_empty());
    assert!(
        property_choices(&figure, axes.id, &"line.colour".parse().unwrap()).is_empty(),
        "an axes has no line colour"
    );
    assert!(
        property_choices(&figure, figure.id, &"font_size_pt".parse().unwrap()).is_empty(),
        "a number is typed, not chosen"
    );
}

// Why: a line, a fill, the markers and each of their parts are hidden by `visible`, so no
// choice of a colour, a dash pattern or a marker shape may mean that nothing is drawn: a
// reader who picked it would be left with a part that is shown and invisible, which the
// `visible` checkbox beside it would contradict.
#[test]
fn no_colour_dash_pattern_or_marker_shape_is_a_choice_of_none() {
    for value_type in [
        ValueType::ColourSpec,
        ValueType::DashStyle,
        ValueType::MarkerShape,
    ] {
        let offered = labels(&choices(value_type, None));
        assert!(!offered.is_empty(), "{value_type:?} offers choices");
        assert!(
            !offered.contains(&"None"),
            "{value_type:?} offers a choice of none: {offered:?}"
        );
    }
}

// Why: the choices of a type are asked for by callers with no figure (the control that
// gives an absent value one, the interpreter beside a text field), which have no property
// to judge availability at; a reason there would be a claim about a property that was
// never named.
#[test]
fn the_choices_of_a_type_alone_are_all_available() {
    for value_type in WITH_CHOICES {
        assert!(
            choices(value_type, None).iter().all(Choice::available),
            "{value_type:?} marks a choice unavailable with no property to judge it at"
        );
    }
}

// Why: listing the entries of an axes in a legend panel that the figure does not have
// would list them nowhere, which validation refuses, so the editor must show that choice
// disabled with its reason rather than offer a change that fails; a panel the figure has,
// and the legend inside the plot area, stay available. Switching between the two forms
// must keep what the replaced value holds, so that switching back loses nothing.
#[test]
fn a_legend_panel_choice_is_available_only_for_a_panel_the_figure_has() {
    let fig = common::kitchen_sink_figure();
    let named = fig
        .axes
        .iter()
        .find(|axes| matches!(axes.legend, Some(Legend::Panel(_))))
        .expect("the kitchen-sink figure has an axes whose legend names a panel");
    let offered = property_choices(&fig, named.id, &path("legend"));
    assert_eq!(
        labels(&offered),
        ["Inside the plot area", "In a legend panel"]
    );
    assert!(offered.iter().all(Choice::available), "{offered:?}");
    assert_eq!(
        offered[1].value,
        Value::Legend(named.legend.clone().unwrap())
    );

    let inside = fig
        .axes
        .iter()
        .find(|axes| matches!(axes.legend, Some(Legend::Inside(_))))
        .expect("the kitchen-sink figure has an inside legend");
    let offered = property_choices(&fig, inside.id, &path("legend"));
    assert_eq!(
        offered[0].value,
        Value::Legend(inside.legend.clone().unwrap())
    );
    assert!(offered[0].available());
    // With no panel to keep, the choice names the fallback panel 0, which the figure
    // (whose identifiers start at 1) does not have.
    assert_eq!(offered[1].value, Value::Legend(Legend::Panel(NodeId(0))));
    assert!(fig.panel(NodeId(0)).is_none());
    assert!(!offered[1].available(), "{offered:?}");
}

// Why: switching the ticks of an axis between a regular step and explicit values must
// keep what the replaced value holds, so that a user who flips the combo box away and
// back loses nothing they had set.
#[test]
fn tick_choices_keep_the_step_or_the_values_they_replace() {
    let step = Value::Ticks(Ticks::Step {
        step: 0.2,
        origin: -0.1,
    });
    let offered = choices(ValueType::Ticks, Some(&step));
    assert_eq!(
        labels(&offered),
        ["Automatic", "Regular step", "Explicit values"]
    );
    assert_eq!(offered[1].value, step);
    let values = Value::Ticks(Ticks::Values(vec![0.0, 1.0, 2.0]));
    let offered = choices(ValueType::Ticks, Some(&values));
    assert_eq!(offered[2].value, values);
}

// Why: explicit tick labels name the ticks one by one, which validation accepts only
// where the ticks are explicit values of the same number, so the editor must show the
// choice disabled, with its reason, anywhere else rather than offer a change that is
// refused; where the labels already match their values the choice stays available.
#[test]
fn explicit_tick_labels_are_available_only_for_as_many_explicit_tick_values() {
    let (mut fig, axes, _) = common::single_line_figure();
    {
        let a = fig.axes_mut(axes).expect("the fixture has its axes");
        a.y.ticks = Ticks::Values(vec![0.0, 1.0]);
        a.y.tick_labels.text = TickLabelText::Custom {
            labels: vec![Text::plain("zero"), Text::plain("one")],
        };
    }
    let offered = property_choices(&fig, axes, &path("y.tick_labels.text"));
    assert_eq!(labels(&offered), ["Automatic", "Explicit text"]);
    assert!(offered.iter().all(Choice::available), "{offered:?}");

    // The x axis has automatic ticks, so explicit labels would name nothing.
    let offered = property_choices(&fig, axes, &path("x.tick_labels.text"));
    assert!(offered[0].available());
    let reason = offered[1]
        .unavailable
        .expect("explicit labels are unavailable without explicit values");
    assert!(reason.contains("explicit values"), "{reason}");
}
