//! Tests that the gallery covers every chart type and feature that the MVP must demonstrate.
//!
//! WHY: the gallery is the fixture set of the PDF, viewer and documentation tests. If an entry silently stopped
//! producing, say, a mesh-style surface or linked axes, those tests would keep passing while no longer exercising
//! that feature. The checks inspect the figure IR rather than the source text, so they verify what the facade
//! actually built.

use ironlab::ir::{
    AngleUnits, Artist, Axes, AxisSide, Bar, BarOffset, ColourScale, ColourScaleKind,
    ColourScaleLevels, ColourScaleNorm, ColourSpec, ContourPlacement, Dimension, Figure, Grid,
    ImagePlacement, ImagePlane, Interpreter, Limits, NodeId, Orientation, OutOfRange, PerBar,
    PolarView, Projection, Scale, TickLabelText,
};
use ironlab_gallery::{all, find};

type Predicate = fn(&Figure, &Axes, &Artist) -> bool;

fn is_2d(axes: &Axes) -> bool {
    matches!(axes.projection, Projection::TwoD)
}

fn is_3d(axes: &Axes) -> bool {
    matches!(axes.projection, Projection::ThreeD { .. })
}

/// Returns the placement of an artist of either image kind.
fn image_placement(artist: &Artist) -> Option<ImagePlacement> {
    match artist {
        Artist::Image(image) => Some(image.placement),
        Artist::ScalarImage(image) => Some(image.placement),
        _ => None,
    }
}

/// Returns the colour scale that a scalar image names, when it names one of the figure.
fn image_scale<'f>(figure: &'f Figure, artist: &Artist) -> Option<&'f ColourScale> {
    match artist {
        Artist::ScalarImage(image) => figure.colour_scale(image.colour_scale?),
        _ => None,
    }
}

/// Returns whether any out-of-range category of a scale has a policy other than the default of its category.
fn has_a_non_default_policy(scale: &ColourScale) -> bool {
    let differs = |policy: OutOfRange, default: OutOfRange| policy != default;
    let ranged = match &scale.kind {
        ColourScaleKind::Continuous(k) => {
            differs(k.below.policy, OutOfRange::Clamp) || differs(k.above.policy, OutOfRange::Clamp)
        }
        ColourScaleKind::Discrete(k) => {
            differs(k.below.policy, OutOfRange::Clamp) || differs(k.above.policy, OutOfRange::Clamp)
        }
        ColourScaleKind::Indexed(k) => differs(k.outside.policy, OutOfRange::Strict),
        ColourScaleKind::Categorical(k) => differs(k.outside.policy, OutOfRange::Strict),
    };
    ranged || differs(scale.non_finite.policy, OutOfRange::Transparent)
}

/// Returns the bar series of an axes other than the given one.
fn other_bars<'a>(axes: &'a Axes, bar: &'a Bar) -> impl Iterator<Item = &'a Bar> {
    axes.artists.iter().filter_map(move |a| match a {
        Artist::Bar(other) if other.id != bar.id => Some(other),
        _ => None,
    })
}

/// Returns the offset of a bar series in multiples of its width, when it is given so.
fn offset_in_widths(bar: &Bar) -> Option<f64> {
    match bar.offset {
        BarOffset::Widths(k) => Some(k),
        BarOffset::Absolute(_) => None,
    }
}

fn figures() -> Vec<(&'static str, Figure)> {
    all()
        .into_iter()
        .map(|entry| (entry.slug, (entry.build)().into_ir()))
        .collect()
}

/// WHY: each row names a MATLAB chart type from the plan and the IR shape that implements it.
#[test]
fn every_required_chart_type_is_present() {
    let requirements: [(&str, Predicate); 37] = [
        ("plot with lines and markers", |_, axes, artist| {
            is_2d(axes)
                && matches!(artist, Artist::Series(l) if l.z.is_none() && l.draws_line() && l.draws_markers())
        }),
        ("loglog", |_, axes, artist| {
            matches!(artist, Artist::Series(l) if l.draws_line())
                && axes.x.scale == Scale::Log
                && axes.y.scale == Scale::Log
        }),
        ("semilogx", |_, axes, artist| {
            matches!(artist, Artist::Series(l) if l.draws_line())
                && axes.x.scale == Scale::Log
                && axes.y.scale == Scale::Linear
        }),
        ("semilogy", |_, axes, artist| {
            matches!(artist, Artist::Series(l) if l.draws_line())
                && axes.x.scale == Scale::Linear
                && axes.y.scale == Scale::Log
        }),
        ("scatter", |_, axes, artist| {
            is_2d(axes)
                && matches!(artist, Artist::Series(s) if s.z.is_none() && !s.draws_line() && s.draws_markers())
        }),
        ("scatter3", |_, axes, artist| {
            is_3d(axes)
                && matches!(artist, Artist::Series(s) if s.z.is_some() && !s.draws_line() && s.draws_markers())
        }),
        ("contour", |_, axes, artist| {
            is_2d(axes)
                && matches!(artist, Artist::Contour(c) if !c.fill.visible && matches!(c.placement, ContourPlacement::Plane { .. }))
        }),
        ("contourf", |_, axes, artist| {
            is_2d(axes) && matches!(artist, Artist::Contour(c) if c.fill.visible)
        }),
        ("contour3", |_, axes, artist| {
            is_3d(axes)
                && matches!(artist, Artist::Contour(c) if c.placement == ContourPlacement::AtLevel)
        }),
        ("quiver", |_, axes, artist| {
            is_2d(axes) && matches!(artist, Artist::Quiver(q) if q.z.is_none() && q.w.is_none())
        }),
        ("quiver3", |_, axes, artist| {
            is_3d(axes) && matches!(artist, Artist::Quiver(q) if q.z.is_some() && q.w.is_some())
        }),
        ("surf (colourmapped faces)", |_, axes, artist| {
            is_3d(axes)
                && matches!(artist, Artist::Surface(s) if s.face.shown_colour() == Some(ColourSpec::Colourmapped) && s.edge.shown_colour() != Some(ColourSpec::Colourmapped))
        }),
        ("mesh (colourmapped edges)", |_, axes, artist| {
            is_3d(axes)
                && matches!(artist, Artist::Surface(s) if s.edge.shown_colour() == Some(ColourSpec::Colourmapped) && s.face.shown_colour() != Some(ColourSpec::Colourmapped))
        }),
        // WHY: the painter's algorithm cannot draw two surfaces that cut through each other, and a gallery that
        // showed only single height fields would hide the case the depth buffer exists for; an axes must hold two
        // surfaces, with a line and markers among them, so that the gallery shows the crossings resolved.
        (
            "two surfaces, a line and markers in one three-dimensional axes",
            |_, axes, artist| {
                let surfaces = axes
                    .artists
                    .iter()
                    .filter(|a| matches!(a, Artist::Surface(_)))
                    .count();
                let has = |f: fn(&Artist) -> bool| axes.artists.iter().any(f);
                is_3d(axes)
                    && surfaces >= 2
                    && matches!(artist, Artist::Surface(_))
                    && has(|a| matches!(a, Artist::Series(l) if l.z.is_some() && l.draws_line()))
                    && has(|a| matches!(a, Artist::Series(s) if s.z.is_some() && s.draws_markers()))
            },
        ),
        // WHY: a surface in a 2D axes is the pseudocolour plot (MATLAB's `pcolor`), which the compiler draws from
        // directly above with the field colouring the faces and positioning nothing. A curvilinear grid is what such
        // a plot can show and an image cannot, so the entry must use one; otherwise the 2D path would be exercised
        // only on a grid that a mapped image could have drawn.
        (
            "surface in a two-dimensional axes on a curvilinear grid",
            |_, axes, artist| {
                is_2d(axes)
                    && matches!(artist, Artist::Surface(s) if s.face.shown_colour() == Some(ColourSpec::Colourmapped) && matches!(s.grid, Grid::Curvilinear { .. }))
            },
        ),
        ("legend with a named series", |_, axes, artist| {
            axes.legend.is_some() && artist.label().is_some()
        }),
        ("LaTeX math in an axis label", |_, axes, _| {
            [&axes.x, &axes.y, &axes.z].iter().any(|axis| {
                axis.label.as_ref().is_some_and(|l| {
                    l.text.interpreter == Interpreter::Latex && l.text.content.contains('$')
                })
            })
        }),
        // WHY: the image entries are the fixtures of the raster paths of the exporter (an image XObject with a soft
        // mask) and of the viewer (textured quads). A true-colour image carries its colours, and a scalar image maps
        // its numbers through a scale, where a palette of entries and an interpolated colourmap are different rules,
        // so each must be present. Explicit and mirrored pixel ranges, a wall plane and a policy other than the
        // default are the placement and colouring branches that the defaults never reach, so each needs an entry
        // that uses it.
        ("image (true colour)", |_, _, artist| {
            matches!(artist, Artist::Image(_))
        }),
        (
            "scalar image through an indexed scale",
            |figure, _, artist| {
                image_scale(figure, artist)
                    .is_some_and(|scale| matches!(scale.kind, ColourScaleKind::Indexed(_)))
            },
        ),
        (
            "scalar image through a continuous scale",
            |figure, _, artist| {
                image_scale(figure, artist)
                    .is_some_and(|scale| matches!(scale.kind, ColourScaleKind::Continuous(_)))
            },
        ),
        // WHY: a discrete scale bands every value, and a filled contour without levels of its own takes the scale's
        // band edges, so that the contours and the bands agree; and a logarithmic norm places values by their
        // logarithm. Each is a branch of the one mapping rule that a linear continuous scale never reaches.
        (
            "filled contour taking its levels from a discrete scale",
            |figure, _, artist| {
                matches!(artist, Artist::Contour(c) if c.fill.visible && c.levels.is_none()
                && c.colour_scale.and_then(|id| figure.colour_scale(id)).is_some_and(|scale| matches!(
                    &scale.kind,
                    ColourScaleKind::Discrete(d) if matches!(d.levels, ColourScaleLevels::Explicit { .. })
                )))
            },
        ),
        (
            "artist through a logarithmic colour scale",
            |figure, _, artist| {
                artist
                    .colour_mapping()
                    .and_then(|mapping| figure.colour_scale(mapping.colour_scale?))
                    .is_some_and(|scale| scale.kind.norm() == ColourScaleNorm::Log)
            },
        ),
        ("image with explicit pixel ranges", |_, _, artist| {
            image_placement(artist).is_some_and(|p| p.columns.is_some() || p.rows.is_some())
        }),
        ("image with a mirrored pixel range", |_, _, artist| {
            image_placement(artist).is_some_and(|p| {
                [p.columns, p.rows]
                    .into_iter()
                    .flatten()
                    .any(|range| range.first > range.last)
            })
        }),
        (
            "image on a wall of a three-dimensional axes",
            |_, axes, artist| {
                is_3d(axes)
                    && image_placement(artist).is_some_and(|p| {
                        matches!(p.plane, ImagePlane::Xz { .. } | ImagePlane::Yz { .. })
                    })
            },
        ),
        (
            "image through a scale with an out-of-range policy other than the default",
            |figure, _, artist| image_scale(figure, artist).is_some_and(has_a_non_default_policy),
        ),
        // WHY: an image whose offset lies strictly inside the limits of its third axis is placed inside the box and
        // sorted by its depth, whereas one on a face of the box is painted before or after everything else, so the
        // interior placement is a branch of the compiler that the face entries never reach.
        (
            "image at an interior offset of a three-dimensional axes",
            |_, axes, artist| {
                is_3d(axes)
                    && image_placement(artist).is_some_and(|p| {
                        let third = match p.plane {
                            ImagePlane::Xy { .. } => &axes.z,
                            ImagePlane::Xz { .. } => &axes.y,
                            ImagePlane::Yz { .. } => &axes.x,
                        };
                        p.plane.offset().is_some_and(|offset| {
                            matches!(third.limits, Limits::Manual { min, max } if min < offset && offset < max)
                        })
                    })
            },
        ),
        // WHY: bars are a primitive (ADR 0026), so each layout of bars is a different stored geometry rather than a
        // property of a group: upright and flat bars differ in orientation, grouped columns in their offsets in
        // widths, and stacked parts in bases that come from data beneath a part that shares their positions and
        // offset. A histogram is bars that carry a binning record, and the gallery must show bars without one too,
        // so that the record is not mistaken for a requirement of bars.
        (
            "bar (vertical)",
            |_, _, artist| matches!(artist, Artist::Bar(b) if b.orientation == Orientation::Vertical && b.binning.is_none()),
        ),
        (
            "barh",
            |_, _, artist| matches!(artist, Artist::Bar(b) if b.orientation == Orientation::Horizontal && b.binning.is_none()),
        ),
        ("grouped bars", |_, axes, artist| {
            let Artist::Bar(bar) = artist else {
                return false;
            };
            offset_in_widths(bar).is_some_and(|k| {
                k != 0.0
                    && other_bars(axes, bar).any(|other| {
                        other.positions == bar.positions
                            && offset_in_widths(other).is_some_and(|j| j != k)
                    })
            })
        }),
        ("stacked bars", |_, axes, artist| {
            let Artist::Bar(bar) = artist else {
                return false;
            };
            bar.binning.is_none()
                && matches!(bar.base, PerBar::Data(_))
                && other_bars(axes, bar)
                    .any(|other| other.positions == bar.positions && other.offset == bar.offset)
        }),
        (
            "histogram (bars from hist)",
            |_, _, artist| matches!(artist, Artist::Bar(b) if b.binning.is_some()),
        ),
        (
            "two-dimensional histogram (cells from hist2d)",
            |_, _, artist| matches!(artist, Artist::Cells(c) if c.binning.is_some()),
        ),
        (
            "stairs",
            |_, _, artist| matches!(artist, Artist::Stairs(s) if s.binning.is_none()),
        ),
        ("cells", |_, axes, artist| {
            is_2d(axes) && matches!(artist, Artist::Cells(c) if c.binning.is_none())
        }),
        // WHY: an occupancy matrix is cells whose x axis names nothing and is hidden, beside rows named by a
        // categorical y axis read from the top; the hidden axis and the reversed text-labelled axis are the layout
        // branches that ordinary cells never reach.
        (
            "occupancy (cells with a hidden x axis and categorical rows)",
            |_, axes, artist| {
                matches!(artist, Artist::Cells(_))
                    && !axes.x.visible
                    && axes.y.reverse
                    && matches!(axes.y.tick_labels.text, TickLabelText::Custom { .. })
            },
        ),
        // WHY: turned tick labels change how the layout reserves space beneath an axes, which level labels never
        // exercise.
        ("turned tick labels", |_, axes, _| {
            is_2d(axes)
                && (axes.x.tick_labels.angle_deg != 0.0 || axes.y.tick_labels.angle_deg != 0.0)
        }),
    ];

    let figures = figures();
    let missing: Vec<&str> = requirements
        .iter()
        .filter(|(_, predicate)| {
            !figures.iter().any(|(_, figure)| {
                figure.axes.iter().any(|axes| {
                    axes.artists
                        .iter()
                        .any(|artist| predicate(figure, axes, artist))
                })
            })
        })
        .map(|(name, _)| *name)
        .collect();
    assert!(
        missing.is_empty(),
        "no gallery figure demonstrates: {missing:?}"
    );
}

/// Returns the polar view of an axes, when the axes is polar.
fn polar_view(axes: &Axes) -> Option<PolarView> {
    match axes.projection {
        Projection::Polar { polar } => Some(polar),
        _ => None,
    }
}

/// WHY: polar axes (#122) are drawn by a separate layout and decoration path, a sector clip in every backend, and a
/// mapping that bends representing shapes (bar wedges, cell and pixel sectors) while joining data points with chords.
/// Each row names a branch of that path that the defaults never reach, so that the PDF, viewer and documentation
/// tests that iterate the gallery exercise it: a direct artist, a bar wedge, an image warped into a partial sector
/// (manual angular limits, so the radial edges of the frame and the clamp to the sector are drawn), a logarithmic
/// radius, a hole, a clockwise direction with a zero direction other than east, and the two direct 2D-field artists.
#[test]
fn polar_axes_are_covered() {
    let requirements: [(&str, Predicate); 9] = [
        ("polar line", |_, axes, artist| {
            polar_view(axes).is_some() && matches!(artist, Artist::Series(l) if l.draws_line())
        }),
        ("polar scatter coloured by data", |_, axes, artist| {
            polar_view(axes).is_some()
                && matches!(artist, Artist::Series(s) if !s.draws_line() && s.draws_markers() && s.colour.is_some())
        }),
        ("bars in polar axes", |_, axes, artist| {
            polar_view(axes).is_some() && matches!(artist, Artist::Bar(_))
        }),
        (
            "scalar image in a partial polar sector",
            |_, axes, artist| {
                polar_view(axes).is_some()
                    && matches!(axes.x.limits, Limits::Manual { .. })
                    && matches!(artist, Artist::ScalarImage(_))
            },
        ),
        ("logarithmic radius", |_, axes, _| {
            polar_view(axes).is_some() && axes.y.scale == Scale::Log
        }),
        ("polar axes with a hole", |_, axes, _| {
            polar_view(axes).is_some_and(|view| view.hole > 0.0)
        }),
        (
            "clockwise polar axes with angle 0 away from east",
            |_, axes, _| {
                polar_view(axes).is_some_and(|view| view.zero_deg != 0.0) && axes.x.reverse
            },
        ),
        ("filled contour in polar axes", |_, axes, artist| {
            polar_view(axes).is_some() && matches!(artist, Artist::Contour(c) if c.fill.visible)
        }),
        ("surface in polar axes", |_, axes, artist| {
            polar_view(axes).is_some() && matches!(artist, Artist::Surface(_))
        }),
    ];

    let figures = figures();
    let missing: Vec<&str> = requirements
        .iter()
        .filter(|(_, predicate)| {
            !figures.iter().any(|(_, figure)| {
                figure.axes.iter().any(|axes| {
                    axes.artists
                        .iter()
                        .any(|artist| predicate(figure, axes, artist))
                })
            })
        })
        .map(|(name, _)| *name)
        .collect();
    assert!(
        missing.is_empty(),
        "no gallery figure demonstrates: {missing:?}"
    );
}

/// WHY: radar charts, polar histograms and wind roses (#123, #124) are built by facade helpers from the series fill,
/// histograms and stacked bars in polar axes, and each reaches a branch of the compiler that the other polar figures
/// do not: a series filled down to the centre in angle units of one per spoke, bars binned over a turn as wedges and
/// as stairs whose runs are arcs, and stacked wedges in clockwise axes with north up. Each row names one of those
/// branches, so that the PDF, viewer and documentation tests that iterate the gallery exercise it.
#[test]
fn radar_charts_polar_histograms_and_wind_roses_are_covered() {
    let requirements: [(&str, Predicate); 4] = [
        ("radar chart filled down to its base", |_, axes, artist| {
            polar_view(axes).is_some_and(|view| matches!(view.angle_units, AngleUnits::PerTurn(_)))
                && matches!(axes.x.tick_labels.text, TickLabelText::Custom { .. })
                && matches!(artist, Artist::Series(s)
                    if s.base.is_some() && s.fill.visible && s.draws_markers())
        }),
        ("polar histogram drawn as bars", |_, axes, artist| {
            polar_view(axes).is_some() && matches!(artist, Artist::Bar(b) if b.binning.is_some())
        }),
        ("polar histogram drawn as stairs", |_, axes, artist| {
            polar_view(axes).is_some() && matches!(artist, Artist::Stairs(s) if s.binning.is_some())
        }),
        ("wind rose of stacked classes", |_, axes, artist| {
            let stacked =
                |a: &Artist| matches!(a, Artist::Bar(b) if matches!(b.base, PerBar::Data(_)));
            polar_view(axes).is_some_and(|view| view.zero_deg == 90.0)
                && axes.x.reverse
                && stacked(artist)
                && axes.artists.iter().filter(|a| stacked(a)).count() >= 4
        }),
    ];

    let figures = figures();
    let missing: Vec<&str> = requirements
        .iter()
        .filter(|(_, predicate)| {
            !figures.iter().any(|(_, figure)| {
                figure.axes.iter().any(|axes| {
                    axes.artists
                        .iter()
                        .any(|artist| predicate(figure, axes, artist))
                })
            })
        })
        .map(|(name, _)| *name)
        .collect();
    assert!(
        missing.is_empty(),
        "no gallery figure demonstrates: {missing:?}"
    );
}

/// WHY: cylindrical and spherical axes (#122) are drawn by their own coordinate stage, their own decorations (the
/// floor frame and the central z axis of a cylinder, the equator and meridian of a sphere) and images wrapped on discs,
/// walls and spheres. Each row names a branch that no Cartesian or polar figure reaches, so that the PDF, viewer and
/// documentation tests that iterate the gallery exercise it: a surface over an angle–radius grid in a cylinder, a
/// series and a quiver up a cylinder, a surface on a sphere coloured by data with a colourbar, and an image on the
/// sphere with a series over it. The four entries named by the plan must exist under their slugs.
#[test]
fn cylindrical_and_spherical_axes_are_covered() {
    fn is_cylindrical(axes: &Axes) -> bool {
        matches!(axes.projection, Projection::Cylindrical { .. })
    }
    fn is_spherical(axes: &Axes) -> bool {
        matches!(axes.projection, Projection::Spherical { .. })
    }
    let requirements: [(&str, Predicate); 6] = [
        ("surface in cylindrical axes", |_, axes, artist| {
            is_cylindrical(axes) && matches!(artist, Artist::Surface(_))
        }),
        ("line in cylindrical axes", |_, axes, artist| {
            is_cylindrical(axes)
                && matches!(artist, Artist::Series(s) if s.z.is_some() && s.draws_line())
        }),
        ("quiver in cylindrical axes", |_, axes, artist| {
            is_cylindrical(axes) && matches!(artist, Artist::Quiver(q) if q.w.is_some())
        }),
        (
            "surface in spherical axes with a colourbar",
            |figure, axes, artist| {
                is_spherical(axes)
                    && (axes.colourbar.is_some()
                        || figure
                            .panels
                            .iter()
                            .any(|p| matches!(p.content, ironlab::ir::PanelContent::Colourbar(_))))
                    && matches!(artist, Artist::Surface(_))
            },
        ),
        ("image wrapped on a sphere", |_, axes, artist| {
            is_spherical(axes)
                && image_placement(artist)
                    .is_some_and(|p| matches!(p.plane, ImagePlane::Xy { z: Some(_) }))
        }),
        ("line over an image on a sphere", |_, axes, artist| {
            is_spherical(axes)
                && matches!(artist, Artist::Series(s) if s.z.is_some() && s.draws_line())
                && axes.artists.iter().any(|a| image_placement(a).is_some())
        }),
    ];

    let figures = figures();
    let missing: Vec<&str> = requirements
        .iter()
        .filter(|(_, predicate)| {
            !figures.iter().any(|(_, figure)| {
                figure.axes.iter().any(|axes| {
                    axes.artists
                        .iter()
                        .any(|artist| predicate(figure, axes, artist))
                })
            })
        })
        .map(|(name, _)| *name)
        .collect();
    assert!(
        missing.is_empty(),
        "no gallery figure demonstrates: {missing:?}"
    );
    for slug in [
        "cylindrical_surface",
        "antenna_balloon",
        "globe_image",
        "helix",
    ] {
        assert!(find(slug).is_some(), "the gallery has no entry {slug}");
    }
}

/// WHY: a reader browsing the gallery for a radar chart, a wind rose or a polar histogram searches by the name of the
/// chart, which no structural tag read from the IR can supply; each of the three entries must therefore exist under
/// its slug and carry the tag of its chart kind as well as `polar`.
#[test]
fn the_radar_wind_rose_and_polar_histogram_entries_carry_their_chart_tags() {
    for (slug, tag) in [
        ("radar_chart", "radar"),
        ("wind_rose", "wind-rose"),
        ("polar_histogram", "polar-histogram"),
    ] {
        let entry = find(slug).unwrap_or_else(|| panic!("the gallery has no entry {slug}"));
        let figure = (entry.build)();
        let tags = figure.tags();
        for wanted in [tag, "polar"] {
            assert!(
                tags.iter().any(|t| t == wanted),
                "{slug} is not tagged {wanted}: {tags:?}"
            );
        }
    }
}

/// WHY: axes titles and figure titles are laid out differently, and both must be exercised.
#[test]
fn axes_titles_are_present() {
    assert!(
        figures()
            .iter()
            .any(|(_, f)| f.axes.iter().any(|a| a.title.is_some())),
        "no gallery figure has an axes title"
    );
}

fn tile(figure: &Figure, row: u32, col: u32) -> NodeId {
    figure
        .axes
        .iter()
        .find(|a| a.cell.row == row && a.cell.col == col)
        .unwrap_or_else(|| panic!("no axes at tile ({row}, {col})"))
        .id
}

fn group(figure: &Figure, id: NodeId, dim: Dimension) -> Vec<NodeId> {
    let mut ids = figure.linked_axes(id, dim);
    ids.sort();
    ids
}

fn sorted(mut ids: Vec<NodeId>) -> Vec<NodeId> {
    ids.sort();
    ids
}

/// WHY: the linked subplots entry is the fixture for link propagation in the viewer, so it must contain a row
/// linked in y, a column linked in x and an arbitrary pair linked in x, with one axes left unlinked as a control.
#[test]
fn linked_subplots_link_a_row_a_column_and_an_arbitrary_pair() {
    let figure = (find("subplots_linked").expect("the entry exists").build)().into_ir();
    assert_eq!((figure.layout.rows, figure.layout.cols), (2, 3));
    let t = |row, col| tile(&figure, row, col);

    assert_eq!(
        group(&figure, t(0, 0), Dimension::Y),
        sorted(vec![t(0, 0), t(0, 1), t(0, 2)])
    );
    assert_eq!(
        group(&figure, t(1, 0), Dimension::Y),
        vec![t(1, 0)],
        "the bottom row is not linked in y"
    );
    assert_eq!(
        group(&figure, t(0, 0), Dimension::X),
        sorted(vec![t(0, 0), t(1, 0)])
    );
    assert_eq!(
        group(&figure, t(0, 1), Dimension::X),
        sorted(vec![t(0, 1), t(1, 2)])
    );
    assert_eq!(
        group(&figure, t(1, 1), Dimension::X),
        vec![t(1, 1)],
        "the control axes is unlinked in x"
    );
    assert_eq!(
        group(&figure, t(1, 1), Dimension::Y),
        vec![t(1, 1)],
        "the control axes is unlinked in y"
    );
}

/// WHY: the all-x and all-y shortcuts must link every axes along one dimension and leave the other dimension free.
#[test]
fn shortcut_entries_link_every_axes_along_one_dimension() {
    for (slug, linked, free) in [
        ("subplots_all_x", Dimension::X, Dimension::Y),
        ("subplots_all_y", Dimension::Y, Dimension::X),
    ] {
        let figure = (find(slug).expect("the entry exists").build)().into_ir();
        assert!(
            figure.axes.len() >= 2,
            "{slug} needs several axes to demonstrate linking"
        );
        let every: Vec<NodeId> = sorted(figure.axes.iter().map(|a| a.id).collect());
        for axes in &figure.axes {
            assert_eq!(
                group(&figure, axes.id, linked),
                every,
                "{slug}: every axes is linked along {linked:?}"
            );
            assert_eq!(
                group(&figure, axes.id, free),
                vec![axes.id],
                "{slug}: no axes is linked along {free:?}"
            );
        }
    }
}

/// WHY: the unlinked subplots entry is the control case for link propagation, so it must have no links at all.
#[test]
fn unlinked_subplots_have_no_links() {
    let figure = (find("subplots_unlinked").expect("the entry exists").build)().into_ir();
    assert_eq!((figure.layout.rows, figure.layout.cols), (2, 2));
    assert_eq!(figure.axes.len(), 4);
    assert!(
        figure.links.is_empty(),
        "unexpected links: {:?}",
        figure.links
    );
}

/// WHY: the legend toggle entry is the fixture for click-to-toggle visibility, which needs four named series with
/// LaTeX names that all start visible.
#[test]
fn legend_toggle_has_four_visible_latex_named_series() {
    let figure = (find("legend_toggle").expect("the entry exists").build)().into_ir();
    let named: Vec<&Artist> = figure
        .axes
        .iter()
        .filter(|a| a.legend.is_some())
        .flat_map(|a| a.artists.iter())
        .filter(|artist| artist.shown_label().is_some())
        .collect();
    assert_eq!(named.len(), 4);
    for artist in named {
        let name = artist.shown_label().expect("filtered on names");
        assert_eq!(name.interpreter, Interpreter::Latex);
        assert!(
            name.content.contains('$'),
            "the name {:?} contains no math",
            name.content
        );
        assert!(artist.visible(), "every series starts visible");
    }
}

/// WHY: the log axes entry demonstrates the three logarithmic variants side by side, as the plan requires.
#[test]
fn log_axes_has_one_tile_per_variant() {
    let figure = (find("log_axes").expect("the entry exists").build)().into_ir();
    assert_eq!((figure.layout.rows, figure.layout.cols), (1, 3));
    let scales: Vec<(Scale, Scale)> = (0..3)
        .map(|col| {
            let axes = figure
                .axes
                .iter()
                .find(|a| a.cell.col == col)
                .expect("one axes per tile");
            (axes.x.scale, axes.y.scale)
        })
        .collect();
    assert_eq!(
        scales,
        vec![
            (Scale::Log, Scale::Log),
            (Scale::Log, Scale::Linear),
            (Scale::Linear, Scale::Log)
        ]
    );
}

/// WHY: every side of every axis that honours it takes its own layout branch: in 2D the line, tick marks, labels and
/// margin move to the right, the top or the middle of the plot; in 3D the axis is placed on the highest or rightmost
/// box edge, or on the centre of the floor; and the z axis of cylindrical axes stands on the left wall, the right wall
/// or the axis of the cylinder. A reader comparing them, and the exported gallery that reviews the drawing, need them
/// side by side in one figure, so the `axis_sides` entry must hold, in tiles of its own: a 2D axes with each side on
/// x and each side on y, 3D axes with x, y and z on the high side and z through the middle, and cylindrical axes with
/// z on each of the three sides. Every tile must draw something, so that its axes are laid out round real data.
#[test]
fn the_axis_sides_entry_shows_every_side_in_every_projection_that_honours_it() {
    let figure = (find("axis_sides")
        .expect("the gallery has an entry axis_sides")
        .build)()
    .into_ir();
    for axes in &figure.axes {
        assert!(
            !axes.artists.is_empty(),
            "the axes in row {} column {} draws nothing",
            axes.cell.row,
            axes.cell.col
        );
    }
    let is_cylindrical = |axes: &Axes| matches!(axes.projection, Projection::Cylindrical { .. });
    let sides = [AxisSide::Low, AxisSide::Centre, AxisSide::High];
    let mut missing = Vec::new();
    let mut require = |what: String, shown: bool| {
        if !shown {
            missing.push(what);
        }
    };
    for side in sides {
        require(
            format!("2D x on the {side:?} side"),
            figure.axes.iter().any(|a| is_2d(a) && a.x.side == side),
        );
        require(
            format!("2D y on the {side:?} side"),
            figure.axes.iter().any(|a| is_2d(a) && a.y.side == side),
        );
        require(
            format!("cylindrical z on the {side:?} side"),
            figure
                .axes
                .iter()
                .any(|a| is_cylindrical(a) && a.z.side == side),
        );
    }
    type Shows = fn(&Axes) -> bool;
    let three_d: [(&str, Shows); 4] = [
        ("3D x on the high side", |a| a.x.side == AxisSide::High),
        ("3D y on the high side", |a| a.y.side == AxisSide::High),
        ("3D z on the high side", |a| a.z.side == AxisSide::High),
        ("3D z through the middle", |a| a.z.side == AxisSide::Centre),
    ];
    for (what, predicate) in three_d {
        require(
            what.to_owned(),
            figure.axes.iter().any(|a| is_3d(a) && predicate(a)),
        );
    }
    assert!(
        missing.is_empty(),
        "the axis_sides entry does not show: {missing:?}"
    );
}
