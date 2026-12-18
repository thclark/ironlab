//! Shared fixtures for the tests of edits, commands, overlays, selections and the edit
//! wire format.
//!
//! Like the other fixtures, these build figures by constructing the IR directly rather
//! than through the API under test, so that a fault in `Figure::apply` cannot hide in a
//! fixture.

use std::collections::{BTreeMap, BTreeSet};

use ironlab_ir::*;

use super::{FigureBuilder, kitchen_sink_figure};

/// Parses a property path, panicking with the text when it is not valid.
pub fn path(text: &str) -> PropertyPath {
    text.parse()
        .unwrap_or_else(|e| panic!("{text:?} is not a property path: {e:?}"))
}

/// A set of a property of a node.
pub fn set(node: NodeId, at: &str, value: Value) -> Edit {
    Edit::Set {
        node,
        path: path(at),
        value,
    }
}

/// A transaction of the given edits.
pub fn tx(edits: impl IntoIterator<Item = Edit>) -> Transaction {
    Transaction {
        edits: edits.into_iter().collect(),
    }
}

/// Manual limits.
pub fn manual(min: f64, max: f64) -> Limits {
    Limits::Manual { min, max }
}

/// Applies a transaction to a copy of a figure, returning the edited copy and the
/// inverse, and leaving the given figure untouched.
pub fn applied(
    fig: &Figure,
    transaction: &Transaction,
) -> Result<(Figure, Transaction), EditError> {
    let mut copy = fig.clone();
    let inverse = copy.apply(transaction)?;
    Ok((copy, inverse))
}

/// Returns the kind of an artist, found without the API under test.
pub fn artist_kind(artist: &Artist) -> NodeKind {
    match artist {
        Artist::Series(_) => NodeKind::Series,
        Artist::Contour(_) => NodeKind::Contour,
        Artist::Quiver(_) => NodeKind::Quiver,
        Artist::Surface(_) => NodeKind::Surface,
        Artist::Image(_) => NodeKind::Image,
        Artist::ScalarImage(_) => NodeKind::ScalarImage,
        Artist::Bar(_) => NodeKind::Bar,
        Artist::Stairs(_) => NodeKind::Stairs,
        Artist::Cells(_) => NodeKind::Cells,
    }
}

/// Every node of a figure with its kind, in tree order (the figure, its data arrays, its
/// colour scales, its axes each followed by its artists, and its panels), found without
/// the API under test.
pub fn nodes(fig: &Figure) -> Vec<(NodeId, NodeKind)> {
    let mut nodes = vec![(fig.id, NodeKind::Figure)];
    nodes.extend(fig.data.iter().map(|data| (data.id, NodeKind::DataArray)));
    nodes.extend(
        fig.colour_scales
            .iter()
            .map(|scale| (scale.id, NodeKind::ColourScale)),
    );
    for axes in &fig.axes {
        nodes.push((axes.id, NodeKind::Axes));
        nodes.extend(axes.artists.iter().map(|a| (a.id(), artist_kind(a))));
    }
    nodes.extend(fig.panels.iter().map(|panel| (panel.id, NodeKind::Panel)));
    nodes
}

/// The identifiers of the axes of a figure, in order.
pub fn axes_ids(fig: &Figure) -> Vec<NodeId> {
    fig.axes.iter().map(|a| a.id).collect()
}

/// The identifiers of the artists of an axes, in order.
pub fn artist_ids(fig: &Figure, axes: NodeId) -> Vec<NodeId> {
    super::find_axes(fig, axes)
        .artists
        .iter()
        .map(Artist::id)
        .collect()
}

/// A series on the given data, with the defaults of `Series` (a line without markers).
pub fn line(id: NodeId, x: NodeId, y: NodeId) -> Artist {
    Artist::Series(Series {
        id,
        x,
        y,
        ..Series::default()
    })
}

/// A data array node with the given identifier and no name.
pub fn data_node(id: NodeId, array: NdArray) -> Node {
    Node::DataArray(DataArray {
        id,
        name: None,
        array,
    })
}

/// A two-dimensional axes with the given identifier in the top-left cell.
pub fn axes_node(id: NodeId, artists: Vec<Artist>) -> Node {
    Node::Axes(Box::new(Axes {
        id,
        artists,
        ..Axes::default()
    }))
}

/// The figures on which every settable property of every kind of node is reachable
/// somewhere: the kitchen-sink figure, and a copy of it in which every optional title,
/// axis label, legend, artist label and data array name is present, every automatic axis
/// limit is manual (and positive, for logarithmic axes), every colour specification of an
/// artist is a fixed colour, so that the colour components below it are reachable, every
/// out-of-range category of a colour scale has a label and a fixed colour for the same
/// reason, every automatic limit of a colour scale is manual, the ticks of every colour
/// scale take another variant, every contour has levels of its own, both pixel ranges and
/// the plane offset of every image are present, every image on a wall of a
/// three-dimensional axes is moved to the other wall, the faces and edges of bars, the
/// lines and fills of stairs and the edges of cells take a fixed colour, and every stairs
/// has a base.
///
/// Together they set every variant of every tagged value (automatic and manual limits,
/// every projection, every kind of angle units and both polar angles, both grids, both kinds of levels and of band edges, both colourmaps,
/// every quiver scale, both contour placements, every kind of
/// colour scale, and for each image kind every plane), so a path below any variant is
/// reachable in one of them.
pub fn representative_figures() -> Vec<Figure> {
    /// Gives the plane offset and both pixel ranges a value, and moves an image on a wall
    /// to the other wall, so that between the kitchen-sink figure (where each kind lies on
    /// the floor of a 2D axes and on one wall of a 3D axes) and the copy, each kind lies
    /// on every plane in one of the two figures, and every offset and every range of the
    /// copy holds a value. The kitchen-sink figure places wall images only in
    /// three-dimensional axes, so the move keeps the copy valid.
    fn fill_placement(placement: &mut ImagePlacement) {
        placement.plane = match placement.plane {
            ImagePlane::Xy { z } => ImagePlane::Xy {
                z: Some(z.unwrap_or(0.25)),
            },
            ImagePlane::Xz { y } => ImagePlane::Yz {
                x: Some(y.unwrap_or(0.25)),
            },
            ImagePlane::Yz { x } => ImagePlane::Xz {
                y: Some(x.unwrap_or(0.25)),
            },
        };
        for range in [&mut placement.columns, &mut placement.rows] {
            range.get_or_insert(PixelRange {
                first: 0.0,
                last: 1.0,
            });
        }
    }

    let base = kitchen_sink_figure();
    let mut full = base.clone();
    for (k, data) in full.data.iter_mut().enumerate() {
        data.name.get_or_insert_with(|| format!("array {k}"));
    }
    let fixed = ColourSpec::Rgba {
        colour: Colour::rgb(0.0, 114.0 / 255.0, 178.0 / 255.0),
    };
    let painted = OutOfRange::Rgba {
        colour: Colour::rgb(0.0, 114.0 / 255.0, 178.0 / 255.0),
    };
    for (k, axes) in full.axes.iter_mut().enumerate() {
        // Every axes takes a title, on the right, so that an alignment the kitchen-sink
        // figure leaves at its default is set.
        axes.title
            .get_or_insert_with(|| Title::new(format!("axes {k}")))
            .align = TitleAlign::Right;
        for axis in [&mut axes.x, &mut axes.y, &mut axes.z] {
            axis.label
                .get_or_insert_with(|| Label::new(Text::plain("label")));
        }
        axes.legend.get_or_insert_with(Legend::default);
        // Every axes takes a fixed ratio of y and of z, kept by its limits, so that the
        // ratio's values and the variants the kitchen-sink figure leaves at their defaults
        // are set.
        axes.aspect = Aspect::Ratio { y: 2.0, z: 0.5 };
        axes.aspect_adjust = AspectAdjust::Limits;
        // Every axis takes the kind of ticks it does not have in the kitchen-sink figure, so
        // that between the two figures every variant of the ticks of every axis is set:
        // automatic ticks become explicit values with explicit labels, explicit values a
        // regular step with hidden labels, and a regular step explicit values.
        for axis in [&mut axes.x, &mut axes.y, &mut axes.z] {
            (axis.ticks, axis.tick_labels) = match axis.ticks {
                Ticks::Auto => (
                    Ticks::Values(vec![2.0, 5.0]),
                    TickLabels {
                        text: TickLabelText::Custom {
                            labels: vec![Text::plain("two"), Text::new("$5$")],
                        },
                        ..TickLabels::default()
                    },
                ),
                Ticks::Values(_) => (
                    Ticks::Step {
                        step: 0.5,
                        origin: 1.0,
                    },
                    TickLabels {
                        visible: false,
                        ..TickLabels::default()
                    },
                ),
                Ticks::Step { .. } => (Ticks::Values(vec![2.0, 4.0]), TickLabels::default()),
            };
        }
        // The kitchen-sink figure sets manual limits only on some x axes and colour limits.
        for axis in [&mut axes.x, &mut axes.y, &mut axes.z] {
            if axis.limits == Limits::Auto {
                axis.limits = manual(1.0, 10.0);
            }
        }
        for (j, artist) in axes.artists.iter_mut().enumerate() {
            // The kinds of bins the kitchen-sink figure does not give an artist of each kind
            // are spread over the artists of that kind, by their index in the axes, so that
            // every kind of bins of every binning record is set in one of the two figures.
            let other_bins = |taken: &[usize]| {
                let all = [
                    Bins::Count(4),
                    Bins::Width(0.5),
                    Bins::Edges(vec![0.0, 1.0, 2.0]),
                    Bins::Rule(BinRule::Auto),
                ];
                let free: Vec<Bins> = all
                    .into_iter()
                    .enumerate()
                    .filter(|(k, _)| !taken.contains(k))
                    .map(|(_, bins)| bins)
                    .collect();
                free[j % free.len()].clone()
            };
            // A binning record with every optional value present, so that the paths below
            // them are set.
            let recorded = |bins: Bins| Binning {
                bins,
                edges: NodeId(1000),
                range: Some([0.0, 2.0]),
                normalisation: HistNorm::Probability,
                total: 8.0,
                excluded_non_finite: 1,
                excluded_out_of_range: 1,
            };
            match artist {
                // The kitchen-sink bars record bins at edges only, so the others are given
                // here; a bar series that records none gains a record.
                Artist::Bar(a) => match &mut a.binning {
                    Some(binning) => binning.range = binning.range.or(Some([0.0, 2.0])),
                    None => a.binning = Some(recorded(other_bins(&[2]))),
                },
                // The kitchen-sink stairs record a named rule only.
                Artist::Stairs(a) => match &mut a.binning {
                    Some(binning) => binning.range = binning.range.or(Some([0.0, 2.0])),
                    None => a.binning = Some(recorded(other_bins(&[3]))),
                },
                // The kitchen-sink cells record a count along x and a width along y, and a
                // width along x and edges along y; the other kinds are set here, alternating
                // between the two grids.
                Artist::Cells(a) => {
                    let binning = a.binning.get_or_insert(Binning2d {
                        x_bins: Bins::Count(2),
                        y_bins: Bins::Width(1.0),
                        x_edges: NodeId(1000),
                        y_edges: NodeId(1001),
                        x_range: None,
                        y_range: None,
                        normalisation: HistNorm::Count,
                        min_count: None,
                        total: 6.0,
                        excluded_non_finite: 0,
                        excluded_out_of_range: 0,
                    });
                    (binning.x_bins, binning.y_bins) = if j % 2 == 0 {
                        (Bins::Edges(vec![0.0, 1.5, 3.0]), Bins::Count(2))
                    } else {
                        (Bins::Rule(BinRule::Sqrt), Bins::Rule(BinRule::Integers))
                    };
                    binning.x_range.get_or_insert([0.0, 3.0]);
                    binning.y_range.get_or_insert([0.0, 2.0]);
                    binning.min_count.get_or_insert(0.5);
                }
                _ => {}
            }
            match artist {
                Artist::Series(a) => {
                    a.label.get_or_insert_with(|| Label::new("series"));
                    a.line.colour = fixed;
                    a.marker.face = ironlab_ir::FillStyle {
                        visible: true,
                        colour: fixed,
                        ..a.marker.face
                    };
                    a.marker.edge = ironlab_ir::LineStyle {
                        visible: true,
                        colour: fixed,
                        ..a.marker.edge
                    };
                }
                Artist::Contour(a) => {
                    a.label.get_or_insert_with(|| Label::new("contour"));
                    a.line.colour = fixed;
                }
                Artist::Quiver(a) => {
                    a.label.get_or_insert_with(|| Label::new("quiver"));
                    a.line.colour = fixed;
                }
                Artist::Surface(a) => {
                    a.label.get_or_insert_with(|| Label::new("surface"));
                    a.face.colour = fixed;
                    a.edge.colour = fixed;
                }
                Artist::Image(a) => {
                    a.label.get_or_insert_with(|| Label::new("image"));
                    fill_placement(&mut a.placement);
                }
                Artist::ScalarImage(a) => {
                    a.label.get_or_insert_with(|| Label::new("scalar image"));
                    fill_placement(&mut a.placement);
                }
                Artist::Bar(a) => {
                    a.label.get_or_insert_with(|| Label::new("bar"));
                    a.face.colour = fixed;
                    a.edge.colour = fixed;
                }
                // A fill needs a base, so every stairs gains one before it is filled.
                Artist::Stairs(a) => {
                    a.label.get_or_insert_with(|| Label::new("stairs"));
                    a.line.colour = fixed;
                    a.base.get_or_insert(0.0);
                    a.fill = FillStyle {
                        colour: fixed,
                        ..FillStyle::default()
                    };
                }
                Artist::Cells(a) => {
                    a.label.get_or_insert_with(|| Label::new("cells"));
                    a.edge.visible = true;
                    a.edge.colour = fixed;
                }
            }
            if let Artist::Contour(a) = artist {
                a.levels.get_or_insert(Levels::Auto { count: 5 });
            }
        }
    }
    for scale in &mut full.colour_scales {
        scale
            .title
            .get_or_insert_with(|| Title::new(Text::plain("scale")));
        let paint = |category: &mut ColourScaleOutOfRange| {
            category.policy = painted;
            category.key.label.get_or_insert_with(|| Text::plain("key"));
        };
        paint(&mut scale.non_finite);
        // The ticks of each scale take a variant they do not have in the kitchen-sink
        // figure, as the ticks of the axes do.
        let rotate = |ticks: &mut Ticks, labels: &mut TickLabels| {
            (*ticks, *labels) = match ticks {
                Ticks::Auto => (
                    Ticks::Values(vec![2.0, 5.0]),
                    TickLabels {
                        text: TickLabelText::Custom {
                            labels: vec![Text::plain("two"), Text::new("$5$")],
                        },
                        ..TickLabels::default()
                    },
                ),
                Ticks::Values(_) => (
                    Ticks::Step {
                        step: 0.5,
                        origin: 1.0,
                    },
                    TickLabels {
                        visible: false,
                        ..TickLabels::default()
                    },
                ),
                Ticks::Step { .. } => (Ticks::Values(vec![2.0, 4.0]), TickLabels::default()),
            };
        };
        match &mut scale.kind {
            ColourScaleKind::Continuous(c) => {
                paint(&mut c.below);
                paint(&mut c.above);
                rotate(&mut c.ticks, &mut c.tick_labels);
                if c.limits == Limits::Auto {
                    c.limits = manual(1.0, 10.0);
                }
            }
            ColourScaleKind::Discrete(d) => {
                paint(&mut d.below);
                paint(&mut d.above);
                rotate(&mut d.ticks, &mut d.tick_labels);
                if let ColourScaleLevels::Auto { limits, .. } = &mut d.levels
                    && *limits == Limits::Auto
                {
                    *limits = manual(1.0, 10.0);
                }
            }
            ColourScaleKind::Indexed(i) => {
                paint(&mut i.outside);
                rotate(&mut i.ticks, &mut i.tick_labels);
            }
            ColourScaleKind::Categorical(k) => paint(&mut k.outside),
        }
    }
    // Every panel takes a title, aligned otherwise than in the kitchen-sink figure, and
    // every colourbar the length and the title placement it does not have there, so that
    // between the two figures every value of the panel's layout properties is set.
    for panel in &mut full.panels {
        let title = panel
            .title
            .get_or_insert_with(|| Title::new(Text::plain("panel")).with_align(TitleAlign::Left));
        title.align = match title.align {
            TitleAlign::Left => TitleAlign::Centre,
            TitleAlign::Centre => TitleAlign::Right,
            TitleAlign::Right => TitleAlign::Left,
        };
        if let PanelContent::Colourbar(colourbar) = &mut panel.content {
            colourbar.length = match colourbar.length {
                None => Some(0.5),
                Some(_) => None,
            };
            colourbar.title_placement = match colourbar.title_placement {
                ColourbarTitlePlacement::Along => ColourbarTitlePlacement::Above,
                ColourbarTitlePlacement::Above => ColourbarTitlePlacement::Along,
            };
        }
    }
    for axes in &mut full.axes {
        if let Some(colourbar) = &mut axes.colourbar {
            colourbar.title_placement = match colourbar.title_placement {
                ColourbarTitlePlacement::Along => ColourbarTitlePlacement::Above,
                ColourbarTitlePlacement::Above => ColourbarTitlePlacement::Along,
            };
        }
    }
    vec![base, full, projections_figure()]
}

/// A valid figure of three axes, one of each projection that measures angles, each holding a
/// line of three points: polar axes in twelve units per turn with every field of the polar
/// view away from its default; cylindrical axes in radians, drawn clockwise, whose polar view
/// places the radial labels automatically; and spherical axes in four hundred units per turn
/// (gradians) measuring inclination. Between them every variant of the angle units and both
/// polar angles are set, and the line data lie within every automatic sector.
pub fn projections_figure() -> Figure {
    let mut b = FigureBuilder::new();
    b.fig.layout = TileLayout::new(1, 3);
    let x = b.vector(&[1.0, 2.0, 3.0]);
    let y = b.vector(&[1.0, 4.0, 9.0]);
    let projections = [
        Projection::Polar {
            polar: PolarView {
                angle_units: AngleUnits::PerTurn(12.0),
                zero_deg: 90.0,
                hole: 0.25,
                radial_axis_angle: Some(3.0),
            },
        },
        Projection::Cylindrical {
            view3d: View3d {
                azimuth_deg: 20.0,
                ..View3d::default()
            },
            polar: PolarView {
                angle_units: AngleUnits::Radians,
                ..PolarView::default()
            },
        },
        Projection::Spherical {
            view3d: View3d::default(),
            spherical: SphericalView {
                angle_units: AngleUnits::PerTurn(400.0),
                polar_angle: PolarAngle::Inclination,
            },
        },
    ];
    for (col, projection) in (0u32..).zip(projections) {
        let axes = b.axes2d(0, col);
        b.axes(axes).projection = projection;
        // The cylindrical axes runs clockwise.
        b.axes(axes).x.reverse = col == 1;
        let id = b.node();
        b.push(axes, line(id, x, y));
    }
    b.build()
}

/// A figure of streamed data: a 2D axes holding a line on vectors of five values and a
/// contour of a field of shape `[4, 3]` on a rectilinear grid, and a second 2D axes
/// holding another line on vectors of three values.
pub struct Streaming {
    pub fig: Figure,
    pub axes: NodeId,
    pub line: NodeId,
    pub x: NodeId,
    pub y: NodeId,
    pub contour: NodeId,
    pub gx: NodeId,
    pub gy: NodeId,
    pub z: NodeId,
    pub other_axes: NodeId,
    pub other_line: NodeId,
    pub other_x: NodeId,
    pub other_y: NodeId,
}

/// Builds the [`Streaming`] figure. The x data of the first line contains zero, so a
/// logarithmic x axis over it produces a warning.
pub fn streaming_figure() -> Streaming {
    let mut b = FigureBuilder::new();
    b.fig.layout = TileLayout::new(1, 2);
    let axes = b.axes2d(0, 0);
    let x = b.vector(&[0.0, 1.0, 2.0, 3.0, 4.0]);
    let y = b.vector(&[10.0, 11.0, 12.0, 13.0, 14.0]);
    let line_id = b.node();
    b.push(axes, line(line_id, x, y));
    let gx = b.vector(&[0.0, 1.0, 2.0]);
    let gy = b.vector(&[0.0, 1.0, 2.0, 3.0]);
    let z = b.matrix(4, 3, |j, i| (10 * j + i) as f64);
    let contour = b.node();
    b.push(
        axes,
        Artist::Contour(Contour {
            id: contour,
            grid: Grid::Rectilinear { x: gx, y: gy },
            z,
            ..Contour::default()
        }),
    );
    let other_axes = b.axes2d(0, 1);
    let other_x = b.vector(&[1.0, 2.0, 3.0]);
    let other_y = b.vector(&[1.0, 4.0, 9.0]);
    let other_line = b.node();
    b.push(other_axes, line(other_line, other_x, other_y));
    // The colour scale of the contour, added last so that the other identifiers are
    // those the figure had before contours named scales.
    let scale = b.colour_scale(ColourScaleKind::default());
    if let Some(Artist::Contour(c)) = b.fig.artist_mut(contour) {
        c.colour_scale = Some(scale);
    }
    Streaming {
        fig: b.build(),
        axes,
        line: line_id,
        x,
        y,
        contour,
        gx,
        gy,
        z,
        other_axes,
        other_line,
        other_x,
        other_y,
    }
}

/// An array of shape `[rows, cols]` whose values count up from `start`.
pub fn rows(rows: usize, cols: usize, start: f64) -> NdArray {
    NdArray::from_shape(
        vec![rows, cols],
        (0..rows * cols).map(|k| start + k as f64).collect(),
    )
    .expect("the shape matches the values")
}

/// Returns a value of the same type that differs from the given one, chosen so that most
/// such changes keep a valid figure valid; [`Value::Unset`] is returned unchanged.
///
/// The match is exhaustive, so a new variant of [`Value`] must be given a perturbation
/// before the tests compile.
pub fn perturb(value: &Value) -> Value {
    let colour_spec = |spec: &ColourSpec| match spec {
        ColourSpec::Auto | ColourSpec::Colourmapped => ColourSpec::Rgba {
            colour: Colour::rgb(0.25, 0.5, 0.75),
        },
        ColourSpec::Rgba { .. } => ColourSpec::Auto,
    };
    match value {
        Value::Unset => Value::Unset,
        Value::Bool(b) => Value::Bool(!b),
        Value::UInt32(n) => Value::UInt32(n + 1),
        Value::Double(x) if x.is_finite() => Value::Double(x + 1.5),
        Value::Double(_) => Value::Double(1.0),
        Value::Float(x) => Value::Float(if *x > 0.5 { x - 0.25 } else { x + 0.25 }),
        Value::String(s) => Value::String(format!("{s} (edited)")),
        Value::Doubles(values) if values.is_empty() => Value::Doubles(vec![1.0]),
        Value::TrackSizes(sizes) if sizes.is_empty() => Value::TrackSizes(vec![TrackSize::Fit]),
        Value::TrackSizes(sizes) => Value::TrackSizes(
            sizes
                .iter()
                .map(|size| match size {
                    TrackSize::Weight(_) => TrackSize::Fit,
                    TrackSize::Fit => TrackSize::Weight(1.5),
                })
                .collect(),
        ),
        Value::Doubles(values) => Value::Doubles(values.iter().map(|v| v + 0.25).collect()),
        Value::Strings(values) if values.is_empty() => Value::Strings(vec!["edited".to_owned()]),
        Value::Strings(values) => Value::Strings(values.iter().skip(1).cloned().collect()),
        Value::Texts(texts) => Value::Texts(
            texts
                .iter()
                .map(|t| Text::plain(format!("{} (edited)", t.content)))
                .collect(),
        ),
        Value::Text(text) => Value::Text(Text {
            content: format!("{} (edited)", text.content),
            interpreter: text.interpreter,
        }),
        Value::Title(title) => Value::Title(Title {
            visible: !title.visible,
            ..title.clone()
        }),
        Value::Label(label) => Value::Label(Label {
            visible: !label.visible,
            ..label.clone()
        }),
        Value::Interpreter(Interpreter::Latex) => Value::Interpreter(Interpreter::None),
        Value::Interpreter(Interpreter::None) => Value::Interpreter(Interpreter::Latex),
        Value::FigureSize(size) => Value::FigureSize(FigureSize {
            width_mm: size.width_mm + 10.0,
            height_mm: size.height_mm,
        }),
        // There is only one font set.
        Value::FontSetId(id) => Value::FontSetId(*id),
        Value::Embolden(Embolden::Semibold) => Value::Embolden(Embolden::Regular),
        Value::Embolden(_) => Value::Embolden(Embolden::Semibold),
        Value::Colour(colour) => {
            let other = Colour::rgb(0.25, 0.5, 0.75);
            Value::Colour(if *colour == other {
                Colour::BLACK
            } else {
                other
            })
        }
        Value::TileLayout(layout) => Value::TileLayout(TileLayout {
            rows: layout.rows + 1,
            ..layout.clone()
        }),
        Value::Links(links) => Value::Links(links[..links.len().saturating_sub(1)].to_vec()),
        Value::Parameters(parameters) => {
            let mut parameters = parameters.clone();
            parameters.insert("edited".to_owned(), Parameter::Bool(true));
            Value::Parameters(parameters)
        }
        Value::Cell(cell) => Value::Cell(Cell {
            col_span: cell.col_span + 1,
            ..*cell
        }),
        Value::Projection(Projection::TwoD) => Value::Projection(Projection::ThreeD {
            view3d: View3d::default(),
        }),
        Value::Projection(Projection::ThreeD { .. }) => Value::Projection(Projection::TwoD),
        Value::Projection(Projection::Polar { .. }) => Value::Projection(Projection::TwoD),
        Value::Projection(
            Projection::Cylindrical { view3d, .. } | Projection::Spherical { view3d, .. },
        ) => Value::Projection(Projection::ThreeD { view3d: *view3d }),
        Value::PolarView(view) => Value::PolarView(PolarView {
            zero_deg: view.zero_deg + 15.0,
            ..*view
        }),
        Value::SphericalView(view) => Value::SphericalView(SphericalView {
            polar_angle: match view.polar_angle {
                PolarAngle::Elevation => PolarAngle::Inclination,
                PolarAngle::Inclination => PolarAngle::Elevation,
            },
            ..*view
        }),
        Value::AngleUnits(AngleUnits::Degrees) => Value::AngleUnits(AngleUnits::Radians),
        Value::AngleUnits(AngleUnits::Radians) => Value::AngleUnits(AngleUnits::PerTurn(12.0)),
        Value::AngleUnits(AngleUnits::PerTurn(_)) => Value::AngleUnits(AngleUnits::Degrees),
        Value::PolarAngle(PolarAngle::Elevation) => Value::PolarAngle(PolarAngle::Inclination),
        Value::PolarAngle(PolarAngle::Inclination) => Value::PolarAngle(PolarAngle::Elevation),
        Value::AxisSide(AxisSide::Low) => Value::AxisSide(AxisSide::Centre),
        Value::AxisSide(AxisSide::Centre) => Value::AxisSide(AxisSide::High),
        Value::AxisSide(AxisSide::High) => Value::AxisSide(AxisSide::Low),
        Value::View3d(view) => Value::View3d(View3d {
            zoom: view.zoom + 0.5,
            ..*view
        }),
        Value::Axis(axis) => Value::Axis(Axis {
            grid: GridLines {
                visible: !axis.grid.visible,
            },
            ..axis.clone()
        }),
        Value::AxisLine(line) => Value::AxisLine(AxisLine {
            visible: !line.visible,
        }),
        Value::TickMarks(marks) => Value::TickMarks(TickMarks {
            visible: !marks.visible,
        }),
        Value::GridLines(grid) => Value::GridLines(GridLines {
            visible: !grid.visible,
        }),
        Value::Frame(frame) => Value::Frame(Frame {
            visible: !frame.visible,
        }),
        Value::Key(key) => Value::Key(Key {
            visible: !key.visible,
            ..key.clone()
        }),
        Value::Orientation(Orientation::Vertical) => Value::Orientation(Orientation::Horizontal),
        Value::Orientation(Orientation::Horizontal) => Value::Orientation(Orientation::Vertical),
        Value::PerBar(PerBar::Constant(base)) => Value::PerBar(PerBar::Constant(base + 1.0)),
        Value::PerBar(PerBar::Data(_)) => Value::PerBar(PerBar::Constant(0.0)),
        Value::BarWidth(BarWidth::Pitch(fraction)) => {
            Value::BarWidth(BarWidth::Pitch(fraction / 2.0))
        }
        Value::BarWidth(BarWidth::Constant(_) | BarWidth::Data(_)) => {
            Value::BarWidth(BarWidth::Pitch(0.8))
        }
        Value::BarOffset(BarOffset::Widths(widths)) => {
            Value::BarOffset(BarOffset::Widths(widths + 1.0))
        }
        Value::BarOffset(BarOffset::Absolute(_)) => Value::BarOffset(BarOffset::Widths(0.0)),
        Value::Binning(binning) => Value::Binning(Binning {
            total: binning.total + 1.0,
            ..binning.clone()
        }),
        Value::Binning2d(binning) => Value::Binning2d(Binning2d {
            total: binning.total + 1.0,
            ..binning.clone()
        }),
        Value::Bins(Bins::Count(count)) => Value::Bins(Bins::Count(count + 1)),
        Value::Bins(Bins::Width(_) | Bins::Edges(_) | Bins::Rule(_)) => Value::Bins(Bins::Count(3)),
        Value::BinRule(BinRule::Auto) => Value::BinRule(BinRule::Sturges),
        Value::BinRule(_) => Value::BinRule(BinRule::Auto),
        Value::HistNorm(HistNorm::Count) => Value::HistNorm(HistNorm::Density),
        Value::HistNorm(_) => Value::HistNorm(HistNorm::Count),
        Value::UInt64(count) => Value::UInt64(count + 1),
        // Edges become samples at the values themselves, which have as many entries as the
        // values; the stairs stay valid only when the values are strictly monotonic, as
        // samples must be, and an invalid perturbation is refused like any other.
        Value::StairsData(StairsData::Edges { values, .. }) => {
            Value::StairsData(StairsData::Samples {
                positions: *values,
                values: *values,
                step: StepAt::Post,
            })
        }
        Value::StairsData(StairsData::Samples {
            positions: x,
            values,
            step,
        }) => Value::StairsData(StairsData::Samples {
            positions: *x,
            values: *values,
            step: next_step(*step),
        }),
        Value::StepAt(step) => Value::StepAt(next_step(*step)),
        // Unit edges fit any number of cells, so explicit edges become unit edges; there is
        // no array to give unit edges, which are left as they are.
        Value::CellEdges(CellEdges::Unit) => Value::CellEdges(CellEdges::Unit),
        Value::CellEdges(CellEdges::Edges(_)) => Value::CellEdges(CellEdges::Unit),
        Value::CellGap(gap) => Value::CellGap(CellGap {
            x: if gap.x < 0.5 {
                gap.x + 0.25
            } else {
                gap.x - 0.25
            },
            y: gap.y,
        }),
        Value::Scale(Scale::Linear) => Value::Scale(Scale::Log),
        Value::Scale(Scale::Log) => Value::Scale(Scale::Linear),
        Value::Limits(Limits::Auto) => Value::Limits(manual(1.0, 2.0)),
        Value::Limits(Limits::Manual { .. }) => Value::Limits(Limits::Auto),
        Value::Ticks(Ticks::Auto) => Value::Ticks(Ticks::Step {
            step: 0.5,
            origin: 0.0,
        }),
        Value::Ticks(Ticks::Step { .. }) => Value::Ticks(Ticks::Auto),
        Value::Ticks(Ticks::Values(values)) => {
            Value::Ticks(Ticks::Values(values.iter().map(|v| v * 2.0).collect()))
        }
        Value::TickLabels(labels) => Value::TickLabels(TickLabels {
            visible: !labels.visible,
            ..labels.clone()
        }),
        Value::TickLabelText(TickLabelText::Auto) => Value::TickLabelText(TickLabelText::Custom {
            labels: vec![Text::plain("edited")],
        }),
        Value::TickLabelText(TickLabelText::Custom { labels }) => {
            Value::TickLabelText(TickLabelText::Custom {
                labels: labels
                    .iter()
                    .map(|t| Text::plain(format!("{} (edited)", t.content)))
                    .collect(),
            })
        }
        Value::Aspect(Aspect::Auto) => Value::Aspect(Aspect::Equal),
        Value::Aspect(Aspect::Equal) => Value::Aspect(Aspect::Ratio { y: 2.0, z: 1.0 }),
        Value::Aspect(Aspect::Ratio { .. }) => Value::Aspect(Aspect::Auto),
        Value::AspectAdjust(AspectAdjust::Box) => Value::AspectAdjust(AspectAdjust::Limits),
        Value::AspectAdjust(AspectAdjust::Limits) => Value::AspectAdjust(AspectAdjust::Box),
        Value::TitleAlign(TitleAlign::Centre) => Value::TitleAlign(TitleAlign::Left),
        Value::TitleAlign(TitleAlign::Left) => Value::TitleAlign(TitleAlign::Right),
        Value::TitleAlign(TitleAlign::Right) => Value::TitleAlign(TitleAlign::Centre),
        Value::ColourmapName(ColourmapName::Grey) => Value::ColourmapName(ColourmapName::Viridis),
        Value::ColourmapName(_) => Value::ColourmapName(ColourmapName::Grey),
        Value::Legend(Legend::Inside(legend)) => Value::Legend(Legend::Inside(InsideLegend {
            frame: Frame {
                visible: !legend.frame.visible,
            },
            ..legend.clone()
        })),
        Value::Legend(Legend::Panel(panel)) => Value::Legend(Legend::Panel(NodeId(panel.0 + 1))),
        Value::InsideLegend(legend) => Value::InsideLegend(InsideLegend {
            frame: Frame {
                visible: !legend.frame.visible,
            },
            ..legend.clone()
        }),
        Value::LegendEntryLayout(layout) => Value::LegendEntryLayout(LegendEntryLayout {
            order: match layout.order {
                LegendEntryOrder::ColumnMajor => LegendEntryOrder::RowMajor,
                LegendEntryOrder::RowMajor => LegendEntryOrder::ColumnMajor,
            },
            ..*layout
        }),
        Value::LegendEntryColumns(LegendEntryColumns::Auto) => {
            Value::LegendEntryColumns(LegendEntryColumns::Count(2))
        }
        Value::LegendEntryColumns(LegendEntryColumns::Count(_)) => {
            Value::LegendEntryColumns(LegendEntryColumns::Auto)
        }
        Value::LegendEntryOrder(LegendEntryOrder::ColumnMajor) => {
            Value::LegendEntryOrder(LegendEntryOrder::RowMajor)
        }
        Value::LegendEntryOrder(LegendEntryOrder::RowMajor) => {
            Value::LegendEntryOrder(LegendEntryOrder::ColumnMajor)
        }
        Value::NodeId(id) => Value::NodeId(NodeId(id.0 + 1)),
        Value::LegendLocation(LegendLocation::Best) => {
            Value::LegendLocation(LegendLocation::NorthEast)
        }
        Value::LegendLocation(_) => Value::LegendLocation(LegendLocation::Best),
        Value::PanelLocation(PanelLocation::Centre) => {
            Value::PanelLocation(PanelLocation::NorthEast)
        }
        Value::PanelLocation(_) => Value::PanelLocation(PanelLocation::Centre),
        Value::PanelLegend(legend) => Value::PanelLegend(PanelLegend {
            frame: Frame {
                visible: !legend.frame.visible,
            },
            ..legend.clone()
        }),
        Value::PanelContent(PanelContent::Legend(legend)) => {
            Value::PanelContent(PanelContent::Legend(PanelLegend {
                frame: Frame {
                    visible: !legend.frame.visible,
                },
                ..legend.clone()
            }))
        }
        Value::PanelContent(PanelContent::Colourbar(colourbar)) => {
            Value::PanelContent(PanelContent::Colourbar(PanelColourbar {
                orientation: other_orientation(colourbar.orientation),
                ..*colourbar
            }))
        }
        Value::PanelColourbar(colourbar) => Value::PanelColourbar(PanelColourbar {
            orientation: other_orientation(colourbar.orientation),
            ..*colourbar
        }),
        Value::ColourbarOrientation(orientation) => {
            Value::ColourbarOrientation(other_orientation(*orientation))
        }
        Value::InsideColourbar(colourbar) => Value::InsideColourbar(InsideColourbar {
            length: if colourbar.length == 0.5 { 0.8 } else { 0.5 },
            ..*colourbar
        }),
        Value::InsideColourbarSide(InsideColourbarSide::South) => {
            Value::InsideColourbarSide(InsideColourbarSide::North)
        }
        Value::InsideColourbarSide(_) => Value::InsideColourbarSide(InsideColourbarSide::South),
        Value::ColourbarTitlePlacement(ColourbarTitlePlacement::Along) => {
            Value::ColourbarTitlePlacement(ColourbarTitlePlacement::Above)
        }
        Value::ColourbarTitlePlacement(ColourbarTitlePlacement::Above) => {
            Value::ColourbarTitlePlacement(ColourbarTitlePlacement::Along)
        }
        Value::ColourSpec(spec) => Value::ColourSpec(colour_spec(spec)),
        Value::LineStyle(style) => Value::LineStyle(LineStyle {
            width_pt: style.width_pt + 0.5,
            ..*style
        }),
        Value::FillStyle(style) => Value::FillStyle(FillStyle {
            opacity: if style.opacity > 0.5 { 0.25 } else { 0.75 },
            ..*style
        }),
        Value::DashStyle(DashStyle::Solid) => Value::DashStyle(DashStyle::Dashed),
        Value::DashStyle(_) => Value::DashStyle(DashStyle::Solid),
        Value::MarkerStyle(style) => Value::MarkerStyle(MarkerStyle {
            size_pt: style.size_pt + 1.0,
            ..*style
        }),
        Value::MarkerShape(MarkerShape::Square) => Value::MarkerShape(MarkerShape::Circle),
        Value::MarkerShape(_) => Value::MarkerShape(MarkerShape::Square),
        Value::Coords(Coords::Data) => Value::Coords(Coords::AxesFraction),
        Value::Coords(Coords::AxesFraction) => Value::Coords(Coords::Data),
        Value::Grid(Grid::Rectilinear { x, y }) => Value::Grid(Grid::Rectilinear { x: *y, y: *x }),
        Value::Grid(Grid::Curvilinear { x, y }) => Value::Grid(Grid::Curvilinear { x: *y, y: *x }),
        Value::Levels(Levels::Auto { count }) => Value::Levels(Levels::Auto { count: count + 1 }),
        Value::Levels(Levels::Explicit { .. }) => Value::Levels(Levels::Auto { count: 10 }),
        Value::ContourPlacement(ContourPlacement::Plane { .. }) => {
            Value::ContourPlacement(ContourPlacement::AtLevel)
        }
        Value::ContourPlacement(ContourPlacement::AtLevel) => {
            Value::ContourPlacement(ContourPlacement::Plane { z: None })
        }
        Value::QuiverScale(QuiverScale::Auto) => Value::QuiverScale(QuiverScale::Off),
        Value::QuiverScale(QuiverScale::Off) => {
            Value::QuiverScale(QuiverScale::Factor { value: 2.0 })
        }
        Value::QuiverScale(QuiverScale::Factor { .. }) => Value::QuiverScale(QuiverScale::Auto),
        // A placement gains or loses its column range, which keeps every figure valid.
        Value::ImagePlacement(placement) => Value::ImagePlacement(ImagePlacement {
            columns: match placement.columns {
                None => Some(PixelRange {
                    first: 0.0,
                    last: 1.0,
                }),
                Some(_) => None,
            },
            ..*placement
        }),
        // Both centres move together, so a mirrored or single-pixel range stays one.
        Value::PixelRange(range) => Value::PixelRange(PixelRange {
            first: range.first + 1.0,
            last: range.last + 1.0,
        }),
        // The next plane, keeping the offset; a wall in a 2D axes is refused as invalid.
        Value::ImagePlane(ImagePlane::Xy { z }) => Value::ImagePlane(ImagePlane::Xz { y: *z }),
        Value::ImagePlane(ImagePlane::Xz { y }) => Value::ImagePlane(ImagePlane::Yz { x: *y }),
        Value::ImagePlane(ImagePlane::Yz { x }) => Value::ImagePlane(ImagePlane::Xy { z: *x }),
        Value::OutOfRange(OutOfRange::Strict) => Value::OutOfRange(OutOfRange::Transparent),
        Value::OutOfRange(OutOfRange::Transparent) => Value::OutOfRange(OutOfRange::Clamp),
        Value::OutOfRange(OutOfRange::Clamp) => Value::OutOfRange(OutOfRange::Rgba {
            colour: Colour::rgb(0.25, 0.5, 0.75),
        }),
        Value::OutOfRange(OutOfRange::Rgba { .. }) => Value::OutOfRange(OutOfRange::Strict),
        Value::ColourScaleOutOfRange(category) => {
            Value::ColourScaleOutOfRange(ColourScaleOutOfRange {
                key: Key {
                    visible: !category.key.visible,
                    ..category.key.clone()
                },
                ..category.clone()
            })
        }
        // A kind keeps its kind and changes a property that keeps a valid scale valid.
        Value::ColourScaleKind(ColourScaleKind::Continuous(c)) => {
            Value::ColourScaleKind(ColourScaleKind::Continuous(ContinuousColourScale {
                above: ColourScaleOutOfRange {
                    key: Key {
                        visible: !c.above.key.visible,
                        ..c.above.key.clone()
                    },
                    ..c.above.clone()
                },
                ..c.clone()
            }))
        }
        Value::ColourScaleKind(ColourScaleKind::Discrete(d)) => {
            Value::ColourScaleKind(ColourScaleKind::Discrete(DiscreteColourScale {
                above: ColourScaleOutOfRange {
                    key: Key {
                        visible: !d.above.key.visible,
                        ..d.above.key.clone()
                    },
                    ..d.above.clone()
                },
                ..d.clone()
            }))
        }
        Value::ColourScaleKind(ColourScaleKind::Indexed(i)) => {
            Value::ColourScaleKind(ColourScaleKind::Indexed(IndexedColourScale {
                outside: ColourScaleOutOfRange {
                    key: Key {
                        visible: !i.outside.key.visible,
                        ..i.outside.key.clone()
                    },
                    ..i.outside.clone()
                },
                ..i.clone()
            }))
        }
        Value::ColourScaleKind(ColourScaleKind::Categorical(k)) => {
            Value::ColourScaleKind(ColourScaleKind::Categorical(CategoricalColourScale {
                outside: ColourScaleOutOfRange {
                    key: Key {
                        visible: !k.outside.key.visible,
                        ..k.outside.key.clone()
                    },
                    ..k.outside.clone()
                },
                ..k.clone()
            }))
        }
        Value::ContinuousColourScale(c) => Value::ContinuousColourScale(ContinuousColourScale {
            tick_labels: TickLabels {
                visible: !c.tick_labels.visible,
                ..c.tick_labels.clone()
            },
            ..c.clone()
        }),
        Value::DiscreteColourScale(d) => Value::DiscreteColourScale(DiscreteColourScale {
            tick_labels: TickLabels {
                visible: !d.tick_labels.visible,
                ..d.tick_labels.clone()
            },
            ..d.clone()
        }),
        Value::IndexedColourScale(i) => Value::IndexedColourScale(IndexedColourScale {
            tick_labels: TickLabels {
                visible: !i.tick_labels.visible,
                ..i.tick_labels.clone()
            },
            ..i.clone()
        }),
        Value::CategoricalColourScale(k) => Value::CategoricalColourScale(CategoricalColourScale {
            outside: ColourScaleOutOfRange {
                key: Key {
                    visible: !k.outside.key.visible,
                    ..k.outside.key.clone()
                },
                ..k.outside.clone()
            },
            ..k.clone()
        }),
        Value::Colourmap(Colourmap::Named { name, reverse }) => {
            Value::Colourmap(Colourmap::Named {
                name: *name,
                reverse: !reverse,
            })
        }
        Value::Colourmap(Colourmap::Listed { colours }) => Value::Colourmap(Colourmap::Listed {
            colours: colours.iter().rev().copied().collect(),
        }),
        Value::ColourScaleNorm(ColourScaleNorm::Linear) => {
            Value::ColourScaleNorm(ColourScaleNorm::Log)
        }
        Value::ColourScaleNorm(ColourScaleNorm::Log) => {
            Value::ColourScaleNorm(ColourScaleNorm::Linear)
        }
        Value::ColourScaleLevels(ColourScaleLevels::Auto { count, limits }) => {
            Value::ColourScaleLevels(ColourScaleLevels::Auto {
                count: count + 1,
                limits: *limits,
            })
        }
        Value::ColourScaleLevels(ColourScaleLevels::Explicit { values }) => {
            Value::ColourScaleLevels(ColourScaleLevels::Explicit {
                values: values.iter().map(|v| v * 2.0).collect(),
            })
        }
    }
}

/// Returns the next position of the step of stairs drawn through samples.
fn next_step(step: StepAt) -> StepAt {
    match step {
        StepAt::Pre => StepAt::Post,
        StepAt::Post => StepAt::Mid,
        StepAt::Mid => StepAt::Pre,
    }
}

/// Returns the other orientation of a colourbar.
fn other_orientation(orientation: ColourbarOrientation) -> ColourbarOrientation {
    match orientation {
        ColourbarOrientation::Vertical => ColourbarOrientation::Horizontal,
        ColourbarOrientation::Horizontal => ColourbarOrientation::Vertical,
    }
}

/// The number of variants of [`Value`].
///
/// There is no `Value::DataId`: a reference to a data array is a [`Value::NodeId`] like
/// any other reference to a node.
pub const VALUE_VARIANTS: usize = 97;

/// Returns a distinct index from zero for each variant of [`Value`].
///
/// The match is exhaustive, so adding a variant to [`Value`] stops the tests compiling
/// until the variant is given an index here, [`VALUE_VARIANTS`] is raised and
/// [`sample_values`] holds a value of the variant.
pub fn value_variant(value: &Value) -> usize {
    match value {
        Value::Unset => 0,
        Value::Bool(_) => 1,
        Value::UInt32(_) => 2,
        Value::Double(_) => 3,
        Value::Float(_) => 4,
        Value::String(_) => 5,
        Value::PanelContent(_) => 6,
        Value::Doubles(_) => 7,
        Value::Text(_) => 8,
        Value::Interpreter(_) => 9,
        Value::FigureSize(_) => 10,
        Value::FontSetId(_) => 11,
        Value::Colour(_) => 12,
        Value::TileLayout(_) => 13,
        Value::Links(_) => 14,
        Value::Parameters(_) => 15,
        Value::Cell(_) => 16,
        Value::Projection(_) => 17,
        Value::View3d(_) => 18,
        Value::Axis(_) => 19,
        Value::Scale(_) => 20,
        Value::Limits(_) => 21,
        Value::ColourmapName(_) => 22,
        Value::Legend(_) => 23,
        Value::LegendLocation(_) => 24,
        Value::ColourSpec(_) => 25,
        Value::LineStyle(_) => 26,
        Value::DashStyle(_) => 27,
        Value::MarkerStyle(_) => 28,
        Value::MarkerShape(_) => 29,
        Value::ColourScaleNorm(_) => 30,
        Value::ColourScaleLevels(_) => 31,
        Value::Grid(_) => 32,
        Value::Levels(_) => 33,
        Value::ContourPlacement(_) => 34,
        Value::QuiverScale(_) => 35,
        Value::ImagePlacement(_) => 36,
        Value::PixelRange(_) => 37,
        Value::ImagePlane(_) => 38,
        Value::OutOfRange(_) => 39,
        Value::Strings(_) => 40,
        Value::Texts(_) => 48,
        Value::InsideLegend(_) => 41,
        Value::LegendEntryLayout(_) => 42,
        Value::LegendEntryColumns(_) => 43,
        Value::LegendEntryOrder(_) => 44,
        Value::NodeId(_) => 45,
        Value::Ticks(_) => 46,
        Value::TickLabels(_) => 47,
        Value::Coords(_) => 49,
        Value::TrackSizes(_) => 50,
        Value::Aspect(_) => 51,
        Value::AspectAdjust(_) => 52,
        Value::TitleAlign(_) => 53,
        Value::PanelLocation(_) => 54,
        Value::PanelLegend(_) => 55,
        Value::ColourScaleOutOfRange(_) => 56,
        Value::ColourScaleKind(_) => 57,
        Value::ContinuousColourScale(_) => 58,
        Value::DiscreteColourScale(_) => 59,
        Value::IndexedColourScale(_) => 60,
        Value::CategoricalColourScale(_) => 61,
        Value::Colourmap(_) => 62,
        Value::PanelColourbar(_) => 63,
        Value::ColourbarOrientation(_) => 64,
        Value::InsideColourbar(_) => 65,
        Value::InsideColourbarSide(_) => 66,
        Value::ColourbarTitlePlacement(_) => 67,
        Value::Orientation(_) => 68,
        Value::PerBar(_) => 69,
        Value::BarWidth(_) => 70,
        Value::BarOffset(_) => 71,
        Value::Binning(_) => 72,
        Value::StairsData(_) => 73,
        Value::StepAt(_) => 74,
        Value::CellEdges(_) => 75,
        Value::CellGap(_) => 76,
        Value::Binning2d(_) => 77,
        Value::Bins(_) => 78,
        Value::BinRule(_) => 79,
        Value::HistNorm(_) => 80,
        Value::UInt64(_) => 81,
        Value::Embolden(_) => 82,
        Value::PolarView(_) => 83,
        Value::SphericalView(_) => 84,
        Value::AngleUnits(_) => 85,
        Value::PolarAngle(_) => 86,
        Value::AxisSide(_) => 87,
        Value::FillStyle(_) => 88,
        Value::AxisLine(_) => 89,
        Value::TickMarks(_) => 90,
        Value::TickLabelText(_) => 91,
        Value::GridLines(_) => 92,
        Value::Title(_) => 93,
        Value::Label(_) => 94,
        Value::Frame(_) => 95,
        Value::Key(_) => 96,
    }
}

/// One value of every variant of [`Value`], each with non-default content where the type
/// has any, and with finite numbers and colours of eight bits per component so that the
/// values also survive JSON.
pub fn sample_values() -> Vec<Value> {
    let blue = Colour::rgb(0.0, 114.0 / 255.0, 178.0 / 255.0);
    vec![
        Value::Unset,
        Value::Bool(false),
        Value::UInt32(u32::MAX),
        Value::Double(-2.5e-300),
        Value::Float(0.5),
        Value::String("k–ω $\\alpha$".to_owned()),
        Value::PanelContent(PanelContent::Legend(PanelLegend {
            frame: Frame { visible: false },
            layout: LegendEntryLayout {
                columns: LegendEntryColumns::Count(2),
                order: LegendEntryOrder::RowMajor,
            },
            entries: LegendEntries::Explicit(vec![LegendItem::artist(NodeId((1 << 53) + 7))]),
        })),
        Value::PanelLocation(PanelLocation::SouthWest),
        Value::PanelLegend(PanelLegend {
            frame: Frame { visible: true },
            layout: LegendEntryLayout {
                columns: LegendEntryColumns::Auto,
                order: LegendEntryOrder::ColumnMajor,
            },
            entries: LegendEntries::Explicit(vec![LegendItem::custom(
                LegendSample::swatch(blue),
                Text::plain("Lower $s$"),
            )]),
        }),
        Value::Doubles(vec![-1.0, 0.0, 2.5]),
        Value::TrackSizes(vec![TrackSize::Fit, TrackSize::Weight(2.5)]),
        Value::Strings(vec!["surface".to_owned(), "k–ω".to_owned()]),
        Value::Texts(vec![Text::plain("NACA 0012"), Text::new("$Re = 10^6$")]),
        Value::Text(Text::plain("Plain $5")),
        Value::Interpreter(Interpreter::None),
        Value::FigureSize(FigureSize {
            width_mm: 90.5,
            height_mm: 60.25,
        }),
        Value::FontSetId(FontSetId::StixTwo),
        Value::Embolden(Embolden::Medium),
        Value::Colour(Colour::rgba(1.0, 0.0, 128.0 / 255.0, 64.0 / 255.0)),
        Value::TileLayout(TileLayout::new(2, 3)),
        Value::Links(vec![AxisLink {
            dimension: Dimension::Z,
            axes: vec![NodeId(4), NodeId(u64::MAX)],
        }]),
        Value::Parameters(BTreeMap::from([
            ("converged".to_owned(), Parameter::Bool(true)),
            ("reynolds_number".to_owned(), Parameter::Number(1.0e5)),
        ])),
        Value::Cell(Cell {
            row: 1,
            col: 2,
            row_span: 1,
            col_span: 2,
        }),
        Value::Projection(Projection::ThreeD {
            view3d: View3d {
                azimuth_deg: 10.0,
                elevation_deg: -20.0,
                zoom: 2.0,
                pan_x: 0.25,
                pan_y: -0.125,
            },
        }),
        Value::View3d(View3d::default()),
        Value::PolarView(PolarView {
            angle_units: AngleUnits::PerTurn(24.0),
            zero_deg: 90.0,
            hole: 0.25,
            radial_axis_angle: Some(7.5),
        }),
        Value::SphericalView(SphericalView {
            angle_units: AngleUnits::Radians,
            polar_angle: PolarAngle::Inclination,
        }),
        Value::AngleUnits(AngleUnits::PerTurn(12.0)),
        Value::PolarAngle(PolarAngle::Inclination),
        Value::AxisSide(AxisSide::Centre),
        Value::Axis(Axis {
            label: Some(Label::new("$t$")),
            scale: Scale::Log,
            limits: manual(1.0, 100.0),
            reverse: true,
            ticks: Ticks::Values(vec![1.0, 10.0, 100.0]),
            tick_labels: TickLabels {
                text: TickLabelText::Custom {
                    labels: vec![Text::plain("1"), Text::new("$10$"), Text::plain("100")],
                },
                angle_deg: -37.5,
                ..TickLabels::default()
            },
            grid: GridLines { visible: true },
            visible: false,
            line: AxisLine { visible: false },
            tick_marks: TickMarks { visible: false },
            side: AxisSide::High,
        }),
        Value::Ticks(Ticks::Step {
            step: 0.2,
            origin: -0.1,
        }),
        Value::AxisLine(AxisLine { visible: false }),
        Value::TickMarks(TickMarks { visible: false }),
        Value::TickLabels(TickLabels {
            visible: false,
            text: TickLabelText::Custom {
                labels: vec![Text::plain("upper surface"), Text::new("$x/c$")],
            },
            angle_deg: 22.5,
        }),
        Value::TickLabelText(TickLabelText::Custom {
            labels: vec![Text::plain("lower surface"), Text::new("$y/c$")],
        }),
        Value::GridLines(GridLines { visible: true }),
        Value::Frame(Frame { visible: false }),
        Value::Key(Key {
            visible: true,
            label: Some(Text::new("$> u_\\infty$")),
        }),
        Value::Title(
            Title::new("Wake of $u_\\infty$")
                .with_align(TitleAlign::Right)
                .hidden(),
        ),
        Value::Label(Label::new(Text::plain("upper surface")).hidden()),
        Value::Aspect(Aspect::Ratio { y: 0.25, z: 3.0 }),
        Value::AspectAdjust(AspectAdjust::Limits),
        Value::TitleAlign(TitleAlign::Left),
        Value::Scale(Scale::Log),
        Value::Limits(manual(-1.0, 1.0)),
        Value::ColourmapName(ColourmapName::Coolwarm),
        Value::Legend(Legend::Inside(InsideLegend {
            location: LegendLocation::SouthWest,
            frame: Frame { visible: false },
            ..InsideLegend::default()
        })),
        Value::LegendLocation(LegendLocation::Best),
        Value::InsideLegend(InsideLegend {
            visible: true,
            location: LegendLocation::Centre,
            frame: Frame { visible: false },
            layout: LegendEntryLayout {
                columns: LegendEntryColumns::Count(3),
                order: LegendEntryOrder::RowMajor,
            },
            entries: LegendEntries::Explicit(vec![
                LegendItem {
                    full_row: true,
                    ..LegendItem::artist(NodeId((1 << 53) + 5))
                },
                LegendItem::custom(LegendSample::swatch(blue), Text::plain("Upper $s$")),
            ]),
        }),
        Value::LegendEntryLayout(LegendEntryLayout {
            columns: LegendEntryColumns::Auto,
            order: LegendEntryOrder::RowMajor,
        }),
        Value::LegendEntryColumns(LegendEntryColumns::Count(u32::MAX)),
        Value::LegendEntryOrder(LegendEntryOrder::RowMajor),
        Value::NodeId(NodeId((1 << 53) + 3)),
        Value::ColourSpec(ColourSpec::Rgba { colour: blue }),
        Value::LineStyle(LineStyle {
            visible: true,
            colour: ColourSpec::Colourmapped,
            width_pt: 1.25,
            dash: DashStyle::DashDot,
            opacity: 0.625,
        }),
        Value::FillStyle(FillStyle {
            visible: false,
            colour: ColourSpec::Rgba { colour: blue },
            opacity: 0.375,
        }),
        Value::DashStyle(DashStyle::DashDotDot),
        Value::MarkerStyle(MarkerStyle {
            visible: true,
            shape: MarkerShape::TriangleDown,
            size_pt: 6.0,
            face: FillStyle {
                visible: false,
                colour: ColourSpec::Colourmapped,
                opacity: 0.875,
            },
            edge: LineStyle {
                visible: true,
                colour: ColourSpec::Rgba { colour: blue },
                width_pt: 1.25,
                dash: DashStyle::Solid,
                opacity: 0.625,
            },
        }),
        Value::MarkerShape(MarkerShape::Cross),
        Value::Coords(Coords::AxesFraction),
        Value::Grid(Grid::Curvilinear {
            x: NodeId(1),
            y: NodeId(2),
        }),
        Value::Levels(Levels::Explicit {
            values: vec![0.5, 1.5],
        }),
        Value::ContourPlacement(ContourPlacement::Plane { z: Some(-0.5) }),
        Value::QuiverScale(QuiverScale::Factor { value: 0.75 }),
        Value::ImagePlacement(ImagePlacement {
            plane: ImagePlane::Xz { y: Some(-0.5) },
            columns: Some(PixelRange {
                first: -1.5,
                last: 1.5,
            }),
            rows: None,
        }),
        Value::PixelRange(PixelRange {
            first: 2.0,
            last: -2.0,
        }),
        Value::ImagePlane(ImagePlane::Yz { x: Some(0.25) }),
        Value::OutOfRange(OutOfRange::Rgba {
            colour: Colour::rgba(1.0, 0.0, 0.0, 128.0 / 255.0),
        }),
        Value::ColourScaleOutOfRange(ColourScaleOutOfRange {
            policy: OutOfRange::Strict,
            key: Key {
                visible: true,
                label: Some(Text::new("$> 10$")),
            },
        }),
        Value::ColourScaleKind(ColourScaleKind::Categorical(CategoricalColourScale {
            categories: vec![ColourCategory {
                colour: blue,
                label: Text::plain("water"),
            }],
            outside: ColourScaleOutOfRange {
                policy: OutOfRange::Clamp,
                key: Key {
                    visible: false,
                    label: None,
                },
            },
        })),
        Value::ContinuousColourScale(ContinuousColourScale {
            colourmap: Colourmap::Named {
                name: ColourmapName::Magma,
                reverse: true,
            },
            limits: manual(1.0, 1000.0),
            norm: ColourScaleNorm::Log,
            below: ColourScaleOutOfRange {
                policy: OutOfRange::Rgba { colour: blue },
                key: Key {
                    visible: true,
                    label: Some(Text::plain("too low")),
                },
            },
            ..ContinuousColourScale::default()
        }),
        Value::DiscreteColourScale(DiscreteColourScale {
            levels: ColourScaleLevels::Auto {
                count: 4,
                limits: manual(-1.0, 1.0),
            },
            ticks: Ticks::Values(vec![-1.0, 1.0]),
            tick_labels: TickLabels {
                text: TickLabelText::Custom {
                    labels: vec![Text::plain("low"), Text::plain("high")],
                },
                ..TickLabels::default()
            },
            ..DiscreteColourScale::default()
        }),
        Value::IndexedColourScale(IndexedColourScale {
            colours: vec![blue, Colour::BLACK, Colour::WHITE],
            ticks: Ticks::Step {
                step: 1.0,
                origin: 0.0,
            },
            ..IndexedColourScale::default()
        }),
        Value::CategoricalColourScale(CategoricalColourScale {
            categories: vec![
                ColourCategory {
                    colour: Colour::BLACK,
                    label: Text::plain("land"),
                },
                ColourCategory {
                    colour: blue,
                    label: Text::new("$\\infty$"),
                },
            ],
            outside: ColourScaleOutOfRange {
                policy: OutOfRange::Transparent,
                key: Key {
                    visible: true,
                    label: Some(Text::plain("other")),
                },
            },
        }),
        Value::Colourmap(Colourmap::Listed {
            colours: vec![blue, Colour::rgba(1.0, 0.0, 0.0, 128.0 / 255.0)],
        }),
        Value::ColourScaleNorm(ColourScaleNorm::Log),
        Value::ColourScaleLevels(ColourScaleLevels::Explicit {
            values: vec![-2.0, 0.0, 2.5],
        }),
        Value::PanelColourbar(PanelColourbar {
            colour_scale: NodeId((1 << 53) + 11),
            orientation: ColourbarOrientation::Horizontal,
            length: Some(0.25),
            title_placement: ColourbarTitlePlacement::Above,
        }),
        Value::ColourbarOrientation(ColourbarOrientation::Horizontal),
        Value::InsideColourbar(InsideColourbar {
            visible: true,
            colour_scale: NodeId(12),
            side: InsideColourbarSide::West,
            length: 0.625,
            title_placement: ColourbarTitlePlacement::Above,
        }),
        Value::InsideColourbarSide(InsideColourbarSide::East),
        Value::ColourbarTitlePlacement(ColourbarTitlePlacement::Above),
        Value::Orientation(Orientation::Horizontal),
        Value::PerBar(PerBar::Data(NodeId((1 << 53) + 13))),
        Value::BarWidth(BarWidth::Constant(0.375)),
        Value::BarOffset(BarOffset::Absolute(-0.625)),
        Value::Binning(Binning {
            bins: Bins::Edges(vec![0.0, 0.5, 2.0]),
            edges: NodeId((1 << 53) + 23),
            range: Some([0.0, 2.0]),
            normalisation: HistNorm::Cdf,
            total: 64.0,
            excluded_non_finite: 3,
            excluded_out_of_range: (1 << 53) + 19,
        }),
        Value::StairsData(StairsData::Samples {
            positions: NodeId(5),
            values: NodeId((1 << 53) + 15),
            step: StepAt::Mid,
        }),
        Value::StepAt(StepAt::Pre),
        Value::CellEdges(CellEdges::Edges(NodeId((1 << 53) + 17))),
        Value::CellGap(CellGap { x: 0.125, y: 0.25 }),
        Value::Binning2d(Binning2d {
            x_bins: Bins::Rule(BinRule::Scott),
            y_bins: Bins::Width(0.25),
            x_edges: NodeId((1 << 53) + 25),
            y_edges: NodeId(7),
            x_range: None,
            y_range: Some([-1.0, 1.0]),
            normalisation: HistNorm::CountDensity,
            min_count: Some(2.0),
            total: 16.0,
            excluded_non_finite: 0,
            excluded_out_of_range: 4,
        }),
        Value::Bins(Bins::Rule(BinRule::Integers)),
        Value::BinRule(BinRule::Sqrt),
        Value::HistNorm(HistNorm::Percentage),
        Value::UInt64((1 << 53) + 21),
    ]
}

/// A transaction that holds every kind of edit, every kind of inserted node and a set of
/// every sample value, with NaN in a data array, arrays of 8-bit values in a replacement
/// and in an append, and identifiers above 2^53.
///
/// It exercises the encodings only and is not meant to be applied: its sets name paths
/// and nodes that do not match their values.
pub fn every_kind_transaction() -> Transaction {
    let kitchen_sink = kitchen_sink_figure();
    let mut edits: Vec<Edit> = sample_values()
        .into_iter()
        .enumerate()
        .map(|(k, value)| Edit::Set {
            node: NodeId(k as u64),
            path: path("x.limits.min"),
            value,
        })
        .collect();
    let big = NodeId(u64::MAX);
    edits.extend([
        Edit::Insert {
            parent: NodeId(1),
            index: Some(2),
            node: Node::Axes(Box::new(kitchen_sink.axes[0].clone())),
        },
        Edit::Insert {
            parent: NodeId((1 << 53) + 1),
            index: None,
            node: Node::Artist(kitchen_sink.axes[5].artists[1].clone()),
        },
        Edit::Remove { node: big },
        Edit::Move {
            node: NodeId(3),
            parent: NodeId(2),
            index: Some(0),
        },
        Edit::Move {
            node: NodeId(4),
            parent: big,
            index: None,
        },
        Edit::Insert {
            parent: NodeId(1),
            index: Some(0),
            node: Node::DataArray(DataArray {
                id: NodeId((1 << 53) + 9),
                name: Some("pressure, $p$ (Pa)".to_owned()),
                array: NdArray::vector(vec![f64::NAN, -0.0, 2.5]),
            }),
        },
        Edit::Insert {
            parent: NodeId(1),
            index: None,
            node: Node::Panel(kitchen_sink.panels[1].clone()),
        },
        Edit::Insert {
            parent: NodeId(1),
            index: Some(1),
            node: Node::ColourScale(kitchen_sink.colour_scales[0].clone()),
        },
        Edit::ReplaceData {
            node: NodeId(u64::MAX),
            array: NdArray::vector(vec![1.0, f64::NAN, -3.5]),
        },
        Edit::ReplaceData {
            node: NodeId(3),
            array: NdArray::from_shape_u8(vec![2, 2], vec![0, 1, 254, 255])
                .expect("the shape matches the values"),
        },
        Edit::AppendData {
            node: NodeId(0),
            array: rows(2, 3, 0.5),
            retain: Some(10),
        },
        Edit::AppendData {
            node: NodeId(1),
            array: NdArray::vector(vec![]),
            retain: None,
        },
        Edit::AppendData {
            node: NodeId(3),
            array: NdArray::from_shape_u8(vec![1, 2], vec![7, 8])
                .expect("the shape matches the values"),
            retain: Some(3),
        },
    ]);
    tx(edits)
}

/// Returns the set of variant indices of the values set by a transaction.
pub fn value_variants_in(transaction: &Transaction) -> BTreeSet<usize> {
    transaction
        .edits
        .iter()
        .filter_map(|edit| match edit {
            Edit::Set { value, .. } => Some(value_variant(value)),
            _ => None,
        })
        .collect()
}
