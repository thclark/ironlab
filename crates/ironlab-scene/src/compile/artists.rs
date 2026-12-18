//! Drawing of artists in 2D and 3D axes.
//!
//! Every artist is drawn through a [`Space`], which maps a data point to figure space together with its depth
//! (zero in 2D). Each emitted item carries a depth, so 2D axes can keep the emission order while 3D axes sort all
//! items of all artists back to front.

use std::collections::BTreeMap;
use std::sync::Arc;

use ironlab_ir::{
    Artist, Axes, ColourScaleNorm, ColourSpec, Contour, ContourPlacement, Coords as ArtistCoords,
    DashStyle, Levels, LineStyle, NodeId, Quiver, Series, Surface, View3d,
};

use crate::display::{
    Depth, DepthPlane, ImageGeometry, ImageItem, ImageMesh, Item, ItemKind, Point, Rect, Rgba,
    Stroke, Transform,
};
use crate::hit::{ArtistHit, AxisMap, BarHit, CellHit, ImageHit, PixelMap, StepHit};
use crate::maths::camera::{
    Camera, EDGE_DEPTH_LIFT, FACE_DEPTH_BIAS, Plane as BoxFace, back_planes, clamp_elevation,
    depth_plane, fit_to_rect, normalise_box, wrap_azimuth,
};
use crate::maths::contour::{self, Coords, GridRef};
use crate::maths::decimate::{self, Sample};
use crate::maths::{polygon, quiver};

use super::Ctx;
use super::data::{ArtistData, ImageData, Points, Prepared, SeriesColours};
use super::decor::Decor;
use super::image;
use super::limits::Range;
use super::paths::{self, PathBuilder};
use super::plane::{Plane, Warp};
use super::rects::faded;
use super::style::{self, ColourScales, Paint, ResolvedScale};

/// Everything needed to draw one axes.
pub(crate) struct AxesInput<'a> {
    pub axes: &'a Axes,
    pub prepared: &'a [Prepared<'a>],
    pub ranges: &'a [Range; 3],
    /// The colour scales of the figure, resolved once for the whole compilation.
    pub scales: &'a ColourScales<'a>,
    pub decor: &'a Decor,
    pub plot: Rect,
    pub outer: Rect,
    /// The whole page, which bounds what an artist that is not clipped to the plot area can paint.
    pub page: Rect,
}

/// How a 3D axes places a data point in its normalised box before the camera projects it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Stage {
    /// Cartesian axes: each axis is mapped linearly (or by decades) along its own edge of the box.
    Box,
    /// Cylindrical axes: x is the angle about the z axis, y the distance from it and z the height. The disc of radial
    /// fraction 1 has unit diameter, and the radial fraction runs from `hole` at the lower radial limit to 1 at the
    /// upper.
    Cylinder {
        /// The azimuth in the box of angle 0, in radians anticlockwise from +X seen from +Z.
        zero: f64,
        /// The number of radians in the box per unit of angle, negative when the angle runs clockwise.
        per_unit: f64,
        /// The radial fraction of the lower radial limit, in [0, 1).
        hole: f64,
    },
    /// Spherical axes: x is the azimuth, y the polar angle and z the distance from the centre. The sphere of radial
    /// fraction 1 has unit diameter.
    Sphere {
        /// The number of radians in the box per unit of azimuth, negative when the azimuth runs clockwise.
        per_unit: f64,
        /// The number of radians per unit of polar angle.
        polar_per_unit: f64,
        /// Whether the polar angle is measured down from +Z rather than up from the X–Y plane.
        inclination: bool,
    },
}

impl Stage {
    /// Returns the stage of an axes, from its projection and the direction of its angle axis.
    pub fn of(axes: &Axes) -> Self {
        let per_turn = |units: ironlab_ir::AngleUnits| {
            let turn = units.turn();
            if turn.is_finite() && turn > 0.0 {
                std::f64::consts::TAU / turn
            } else {
                std::f64::consts::TAU / 360.0
            }
        };
        let sign = if axes.x.reverse { -1.0 } else { 1.0 };
        match axes.projection {
            ironlab_ir::Projection::Cylindrical { polar, .. } => Stage::Cylinder {
                zero: if polar.zero_deg.is_finite() {
                    polar.zero_deg.to_radians()
                } else {
                    0.0
                },
                per_unit: sign * per_turn(polar.angle_units),
                hole: if polar.hole.is_finite() {
                    polar.hole.clamp(0.0, 0.99)
                } else {
                    0.0
                },
            },
            ironlab_ir::Projection::Spherical { spherical, .. } => Stage::Sphere {
                per_unit: sign * per_turn(spherical.angle_units),
                polar_per_unit: per_turn(spherical.angle_units),
                inclination: spherical.polar_angle == ironlab_ir::PolarAngle::Inclination,
            },
            _ => Stage::Box,
        }
    }

    /// Returns whether the stage bends straight data lines, so that images are drawn through an adaptive lattice and
    /// the axes is framed by circles rather than by the edges of the box.
    pub fn is_curved(&self) -> bool {
        !matches!(self, Stage::Box)
    }

    /// Returns the radius, in normalised box units scaled by `sides`, of the sphere about the centre of the box that
    /// circumscribes what the axes draws: half the diagonal of the box, `√(0.25·s² + 0.25·h²)` for a cylinder of
    /// sides `[s, s, h]`, and 0.5 for a sphere.
    pub fn bounding_radius(&self, sides: [f64; 3]) -> f64 {
        match self {
            Stage::Box => 0.5 * sides.iter().map(|s| s * s).sum::<f64>().sqrt(),
            Stage::Cylinder { .. } => 0.5 * sides[0].max(sides[1]).hypot(sides[2]),
            Stage::Sphere { .. } => 0.5,
        }
    }

    /// Returns which axes of data carry an angle, along which the stage turns rather than stretches.
    pub fn angular(&self) -> [bool; 3] {
        match self {
            Stage::Box => [false; 3],
            Stage::Cylinder { .. } => [true, false, false],
            Stage::Sphere { .. } => [true, true, false],
        }
    }

    /// Returns the number of radians in the box per unit of data along an angular axis `dim`.
    pub fn radians_per_unit(&self, dim: usize) -> f64 {
        match (*self, dim) {
            (Stage::Cylinder { per_unit, .. }, 0) | (Stage::Sphere { per_unit, .. }, 0) => per_unit,
            (Stage::Sphere { polar_per_unit, .. }, 1) => polar_per_unit,
            _ => 0.0,
        }
    }
}

/// An orthographic projection of the data box of a 3D axes into its plot rectangle.
pub(crate) struct Projector {
    pub camera: Camera,
    /// How data points are placed in the normalised box.
    pub stage: Stage,
    lo: [f64; 3],
    hi: [f64; 3],
    log: [bool; 3],
    /// Whether each axis is reversed, which mirrors the normalised box along it.
    reverse: [bool; 3],
    /// The relative lengths of the sides of the box along x, y and z, the longest being 1.
    sides: [f64; 3],
    /// The number of points on the page per unit of the normalised box, before the sides are applied.
    pub scale: f64,
    centre: Point,
}

impl Projector {
    /// Builds the projection for a view, fitting the box to the plot rectangle independently of the view and then
    /// applying the view's zoom about the plot centre and its pan as fractions of the plot size (positive pan moves
    /// right and down).
    ///
    /// The box has sides of the relative lengths `sides` along x, y and z, the longest being 1: a cube for an
    /// automatic aspect, and the proportions of the aspect otherwise. What the axes draws is fitted by the sphere that
    /// circumscribes it (see [`Stage::bounding_radius`]), whose projection is the same disc in every view, so that
    /// rotating the view never changes the size or the proportions of the drawing and every view of it fits the plot
    /// rectangle at a zoom of 1. A curved stage leaves `inset[0]` points between its circumscribing sphere and the left
    /// and right sides of the plot rectangle, and `inset[1]` points above and below it, for the tick labels placed
    /// round its frame; a Cartesian box ignores
    /// it, because its labels have margins of their own. Data points are placed in the box by `stage`.
    pub fn new(
        view: View3d,
        ranges: &[Range; 3],
        plot: Rect,
        sides: [f64; 3],
        stage: Stage,
        inset: [f64; 2],
    ) -> Self {
        let camera = Camera {
            azimuth_deg: wrap_azimuth(view.azimuth_deg),
            elevation_deg: clamp_elevation(view.elevation_deg),
        };
        let zoom = if view.zoom.is_finite() && view.zoom > 0.0 {
            view.zoom
        } else {
            1.0
        };
        let finite_or_zero = |p: f64| if p.is_finite() { p } else { 0.0 };
        let (pan_x, pan_y) = (finite_or_zero(view.pan_x), finite_or_zero(view.pan_y));
        let (fit, offset) = fit_to_rect(plot.width, plot.height);
        let usable = sides.iter().all(|s| s.is_finite() && *s > 0.0);
        let sides = if usable { sides } else { [1.0; 3] };
        // `fit_to_rect` fits the sphere of radius √3/2 that circumscribes the unit cube. What the axes draws is fitted
        // by its own circumscribing sphere instead: the box of its sides, the cylinder of unit diameter (scaled across
        // by the sides) and its height, or the sphere of unit diameter. Every orthographic view of a sphere is the
        // same disc, so the size never changes as the view turns.
        let fit = match stage {
            // Half the diagonal, written as the whole diagonal over √3 so that Cartesian boxes keep their exact scale.
            Stage::Box => fit * 3f64.sqrt() / sides.iter().map(|s| s * s).sum::<f64>().sqrt(),
            // The circumscribing sphere fills the plot rectangle less `inset` across and down on each side, the room
            // the tick labels placed round the frame take, but never less than a quarter of the shorter side.
            _ => {
                let half = fit * (0.5 * 3f64.sqrt());
                let room = |v: f64| if v.is_finite() { v.max(0.0) } else { 0.0 };
                let across = 0.5 * plot.width.max(0.0) - room(inset[0]);
                let down = 0.5 * plot.height.max(0.0) - room(inset[1]);
                across.min(down).max(0.25 * half) / stage.bounding_radius(sides)
            }
        };
        Self {
            camera,
            stage,
            lo: ranges.map(|r| r.min),
            hi: ranges.map(|r| r.max),
            log: ranges.map(|r| r.log),
            reverse: ranges.map(|r| r.reverse),
            sides,
            scale: fit * zoom,
            centre: Point::new(
                plot.x + offset[0] + pan_x * plot.width,
                plot.y + offset[1] + pan_y * plot.height,
            ),
        }
    }

    /// Maps a data point along each axis into `[-0.5, 0.5]`, in which the lower limit of an axis is at −0.5 and its
    /// upper limit at 0.5, or the other way round when the axis is reversed. In Cartesian axes this is the point in
    /// the normalised box, so that every artist, tick, grid line and label placed through the box is mirrored along a
    /// reversed axis alike.
    pub fn along_axes(&self, p: [f64; 3]) -> [f64; 3] {
        let n = normalise_box(p, self.lo, self.hi, self.log);
        std::array::from_fn(|k| if self.reverse[k] { -n[k] } else { n[k] })
    }

    /// Maps a data point into the normalised box `[-0.5, 0.5]³` through the stage of the axes.
    ///
    /// In Cartesian axes this is [`Projector::along_axes`]. In cylindrical axes the point lies at radial fraction
    /// `ρ = hole + (1 − hole)·t_r`, where `t_r` is the position of the radius between its limits (mirrored when y is
    /// reversed), at azimuth `φ = zero + θ·per_unit`, as `(0.5·ρ·cos φ, 0.5·ρ·sin φ, n_z)`. In spherical axes the
    /// radius on z gives `ρ = t_r` likewise, the polar angle gives the elevation `ε` (directly, or as `π/2` less an
    /// inclination), and the point is `0.5·ρ·(cos ε cos φ, cos ε sin φ, sin ε)`. A radius beyond the centre side of
    /// its limits (`t_r < 0`) has no position, as in polar axes, so every component is NaN and nothing is reflected
    /// through the centre.
    pub fn normalise(&self, p: [f64; 3]) -> [f64; 3] {
        self.place(p, false)
    }

    /// Maps a data point into the normalised box as [`Projector::normalise`] does, except that a radius beyond the
    /// centre side of its limits is placed at the lower limit, on the edge of the hole or at the centre, which is
    /// where the pixel edges of an image that reach past the centre are drawn.
    pub fn normalise_held(&self, p: [f64; 3]) -> [f64; 3] {
        self.place(p, true)
    }

    fn place(&self, p: [f64; 3], hold: bool) -> [f64; 3] {
        let radial = |t: f64| {
            if t >= -1e-12 || hold {
                t.max(0.0)
            } else {
                f64::NAN
            }
        };
        match self.stage {
            Stage::Box => self.along_axes(p),
            Stage::Cylinder {
                zero,
                per_unit,
                hole,
            } => {
                let n = self.along_axes(p);
                let rho = hole + (1.0 - hole) * radial(n[1] + 0.5);
                let phi = zero + p[0] * per_unit;
                [0.5 * rho * phi.cos(), 0.5 * rho * phi.sin(), n[2]]
            }
            Stage::Sphere {
                per_unit,
                polar_per_unit,
                inclination,
            } => {
                let n = self.along_axes(p);
                let rho = radial(n[2] + 0.5);
                let phi = p[0] * per_unit;
                let angle = p[1] * polar_per_unit;
                let eps = if inclination {
                    std::f64::consts::FRAC_PI_2 - angle
                } else {
                    angle
                };
                [
                    0.5 * rho * eps.cos() * phi.cos(),
                    0.5 * rho * eps.cos() * phi.sin(),
                    0.5 * rho * eps.sin(),
                ]
            }
        }
    }

    /// Returns the relative lengths of the sides of the box along x, y and z.
    pub fn sides(&self) -> [f64; 3] {
        self.sides
    }

    /// Projects a point of the normalised box to figure space, returning its depth as well.
    pub fn project(&self, n: [f64; 3]) -> Option<(Point, f64)> {
        if !n.iter().all(|c| c.is_finite()) {
            return None;
        }
        let projected = self
            .camera
            .project(std::array::from_fn(|k| n[k] * self.sides[k]));
        let p = Point::new(
            self.centre.x + self.scale * projected.screen[0],
            self.centre.y - self.scale * projected.screen[1],
        );
        (paths::finite(p) && projected.depth.is_finite()).then_some((p, projected.depth))
    }
}

/// The mapping from data space to figure space.
#[derive(Clone, Copy)]
pub(crate) enum Space<'a> {
    /// A two-dimensional axes, Cartesian or polar.
    TwoD(Plane),
    ThreeD(&'a Projector),
}

impl Space<'_> {
    /// Maps the point at index `i` of a series to a sample, or returns `None` when it cannot be placed.
    fn sample(&self, source_index: usize, p: [f64; 3]) -> Option<Sample> {
        let (position, depth) = self.map(p)?;
        Some(Sample {
            source_index,
            position,
            depth,
        })
    }

    /// Maps a data point to figure space and depth, or returns `None` when it cannot be placed.
    pub fn map(&self, p: [f64; 3]) -> Option<(Point, f64)> {
        match self {
            Space::TwoD(plane) => plane.map([p[0], p[1]]).map(|q| (q, 0.0)),
            Space::ThreeD(projector) => projector.project(projector.normalise(p)),
        }
    }

    fn is_3d(&self) -> bool {
        matches!(self, Space::ThreeD(_))
    }

    /// Returns this space with each dimension of a 2D axes whose values are fractions of the plot area mapped onto
    /// the plot area instead of through the axis.
    ///
    /// A fraction maps 0 to the left or bottom edge of `plot` and 1 to its right or top edge, linearly, whatever the
    /// limits, scale or direction of the axis, so it is an [`AxisMap`] over `[0, 1]` laid on the physical extent of
    /// the plot area. A data dimension keeps the axis's own map, which is the single place where the limits, scale
    /// and direction of the axis are applied. In polar axes a fraction is a fraction of the sector or of the radial
    /// span, from the lower limit to the upper limit, so that a horizontal line at a fraction is a circle and a
    /// vertical one a spoke. A 3D axes has no plot area to take a fraction of, so its space is returned unchanged
    /// (validation reports such an artist as an error).
    pub fn blended(self, coords: [ArtistCoords; 2], plot: Rect) -> Self {
        let Space::TwoD(plane) = self else {
            return self;
        };
        let Plane { x, y, warp } = plane;
        let fraction = |start: f64, end: f64| AxisMap {
            min: 0.0,
            max: 1.0,
            log: false,
            start,
            end,
        };
        if let Warp::Polar { .. } = warp {
            let along = |map: AxisMap, coords: ArtistCoords| match coords {
                ArtistCoords::Data => map,
                ArtistCoords::AxesFraction => fraction(map.start, map.end),
            };
            return Space::TwoD(Plane {
                x: along(x, coords[0]),
                y: along(y, coords[1]),
                warp,
            });
        }
        Space::TwoD(Plane {
            x: match coords[0] {
                ArtistCoords::Data => x,
                ArtistCoords::AxesFraction => fraction(plot.x, plot.right()),
            },
            y: match coords[1] {
                ArtistCoords::Data => y,
                ArtistCoords::AxesFraction => fraction(plot.bottom(), plot.y),
            },
            warp,
        })
    }
}

/// A drawable item with the depth at which it is sorted in 3D.
pub(crate) type Prim = (f64, Item);

/// Everything the artists of one axes drew.
pub(crate) struct Drawn {
    /// The items, tagged with the depths at which a 3D axes sorts them.
    pub prims: Vec<Prim>,
    /// The points each series drew, for picking and datatips.
    pub hits: Vec<ArtistHit>,
    /// The placement of each image drawn in a 2D axes, for finding the pixel under a pointer.
    pub images: Vec<ImageHit>,
    /// Every bar drawn, for finding the bar under a pointer.
    pub bars: Vec<BarHit>,
    /// Every step of stairs drawn, for finding the step under a pointer.
    pub steps: Vec<StepHit>,
    /// Every cell drawn, for finding the cell under a pointer.
    pub cells: Vec<CellHit>,
    /// The number of data cells drawn by each artist whose geometry a backend may rasterise, by artist.
    ///
    /// The count is of the cells the artist actually drew, not of the cells its data holds. A backend thresholds on
    /// it to decide whether drawing the artist as vector geometry is worth the file size, so what matters is the
    /// geometry that would be drawn: a cell dropped for a NaN corner, or one removed by decimation, costs nothing
    /// and must not count towards rasterising the rest.
    pub dense: BTreeMap<NodeId, u64>,
}

/// State shared while drawing the artists of one axes.
pub(super) struct Draw<'a, 'f> {
    /// The compilation, to which an artist skipped while it is drawn is reported.
    ctx: &'a mut Ctx<'f>,
    /// The mapping of the artist being drawn: the axes' own, or a blend of it with the plot area for a series that
    /// places a dimension in axes-fraction coordinates.
    pub(super) space: Space<'a>,
    /// The colour scales of the figure, through which artists map their numbers to colours.
    pub(super) scales: &'a ColourScales<'a>,
    /// The lower limit of each axis: planar contours without an explicit height are drawn at the lower z limit,
    /// and an image whose plane has no offset lies at the lower limit of the third axis of its plane.
    low: [f64; 3],
    /// The axes being drawn, named by the hit-map entry of each artist.
    pub(super) axes: ironlab_ir::NodeId,
    /// The number of points a series is decimated to for this plot rectangle.
    target: usize,
    /// The rectangle the geometry of the artist being drawn is clipped to, outside which nothing is drawn: the plot
    /// area of a 2D axes, the tile of a 3D axes, or the page for an artist that is not clipped.
    pub(super) clip: Rect,
    out: Vec<Prim>,
    /// The points each artist drew, for picking and datatips.
    hits: Vec<ArtistHit>,
    /// The placement of each image drawn in a 2D axes, for finding the pixel under a pointer.
    images: Vec<ImageHit>,
    /// Every bar drawn, for finding the bar under a pointer.
    pub(super) bars: Vec<BarHit>,
    /// Every step of stairs drawn, for finding the step under a pointer.
    pub(super) steps: Vec<StepHit>,
    /// Every cell drawn, for finding the cell under a pointer.
    pub(super) cells: Vec<CellHit>,
    /// The number of data cells drawn by each artist whose geometry a backend may rasterise, by artist.
    pub(super) dense: BTreeMap<NodeId, u64>,
}

impl Draw<'_, '_> {
    /// Emits an item at a depth, and reports whether there was one to emit.
    pub(super) fn push(&mut self, depth: f64, item: Option<Item>) -> bool {
        match item {
            Some(item) => {
                self.out.push((depth, item));
                true
            }
            None => false,
        }
    }

    /// Emits an item at a sort key, giving it the depth `depth` builds when the axes is three-dimensional; the
    /// items of a 2D axes carry no depth. Reports whether there was an item to emit.
    fn push_at(&mut self, key: f64, item: Option<Item>, depth: impl FnOnce() -> Depth) -> bool {
        let item = if self.space.is_3d() {
            item.map(|item| paths::with_depth(item, depth()))
        } else {
            item
        };
        self.push(key, item)
    }

    /// Records the points an artist drew, merging the samples of its line and of its markers.
    fn record(&mut self, artist: ironlab_ir::NodeId, mut samples: Vec<Sample>) {
        samples.sort_by_key(|s| s.source_index);
        samples.dedup_by_key(|s| s.source_index);
        if !samples.is_empty() {
            self.hits.push(ArtistHit {
                axes: self.axes,
                artist,
                samples,
            });
        }
    }
}

/// Draws every visible artist of an axes in artist order.
///
/// Returns the items tagged with their depths, the drawn points of every series, each carrying the index
/// it has in the artist's data arrays, the placement of every image drawn in a 2D axes, and the cell count of every
/// artist a backend may rasterise. An artist that cannot be drawn after all (an image whose corners cannot be
/// placed) is reported to `ctx` with a warning naming it.
pub(super) fn draw_artists(
    ctx: &mut Ctx<'_>,
    input: &AxesInput,
    primaries: &[Paint],
    space: &Space,
) -> Drawn {
    let axes_clip = if space.is_3d() {
        input.outer
    } else {
        input.plot
    };
    let mut draw = Draw {
        ctx,
        space: *space,
        scales: input.scales,
        low: input.ranges.map(|r| r.min),
        axes: input.axes.id,
        target: decimate::target_points(input.plot.width),
        clip: axes_clip,
        out: Vec::new(),
        hits: Vec::new(),
        images: Vec::new(),
        bars: Vec::new(),
        steps: Vec::new(),
        cells: Vec::new(),
        dense: BTreeMap::new(),
    };
    for (prepared, primary) in input.prepared.iter().zip(primaries) {
        let Some(data) = &prepared.data else { continue };
        if !prepared.artist.visible() {
            continue;
        }
        let placement = Placement::of(prepared.artist);
        draw.space = space.blended(placement.coords, input.plot);
        draw.clip = if space.is_3d() {
            axes_clip
        } else {
            placement.clip_rect(input.plot, input.page)
        };
        match (prepared.artist, data) {
            (
                Artist::Series(series),
                ArtistData::Series {
                    points,
                    sizes,
                    colours,
                },
            ) => draw_series(&mut draw, series, *points, *sizes, *colours, *primary),
            (Artist::Contour(c), ArtistData::Contour(grid)) => draw_contour(&mut draw, c, grid),
            (
                Artist::Quiver(q),
                ArtistData::Quiver {
                    points,
                    vectors,
                    scale,
                },
            ) => draw_quiver(&mut draw, q, *points, *vectors, *scale, *primary),
            (
                Artist::Surface(s),
                ArtistData::Surface {
                    grid,
                    colours,
                    face_alpha,
                    edge_alpha,
                },
            ) => {
                let alpha = SurfaceAlpha {
                    face: *face_alpha,
                    edge: *edge_alpha,
                };
                draw_surface(&mut draw, s, grid, *colours, alpha)
            }
            (Artist::Image(_) | Artist::ScalarImage(_), ArtistData::Image(image)) => {
                let scale = draw.scales.of(prepared.artist);
                draw_image(&mut draw, prepared.artist.id(), image, scale)
            }
            (Artist::Bar(bar), ArtistData::Bars(bars)) => {
                super::bars::draw_bars(&mut draw, bar, bars, *primary);
            }
            (Artist::Stairs(stairs), ArtistData::Stairs(geometry)) => {
                super::bars::draw_stairs(&mut draw, stairs, geometry, *primary);
            }
            (Artist::Cells(cells), ArtistData::Cells(data)) => {
                let scale = draw.scales.of(prepared.artist);
                super::cells::draw_cells(&mut draw, cells, data, scale);
            }
            _ => {}
        }
    }
    Drawn {
        prims: draw.out,
        hits: draw.hits,
        images: draw.images,
        bars: draw.bars,
        steps: draw.steps,
        cells: draw.cells,
        dense: draw.dense,
    }
}

/// How a series is placed in a 2D axes: the coordinates of its x and y values and whether its clipping is
/// released along the dimensions it places as fractions of the plot area. Every other artist places data along every
/// dimension and is clipped.
#[derive(Clone, Copy)]
pub(crate) struct Placement {
    pub coords: [ArtistCoords; 2],
    pub clip: bool,
}

impl Placement {
    pub fn of(artist: &Artist) -> Self {
        match artist {
            Artist::Series(series) => Self {
                coords: [series.x_coords, series.y_coords],
                clip: series.clip,
            },
            _ => Self {
                coords: [ArtistCoords::Data; 2],
                clip: true,
            },
        }
    }

    /// Returns the rectangle the artist is clipped to in a 2D axes with the plot area `plot` on the page `page`.
    ///
    /// Releasing the clip (`clip` false) releases it only along a dimension placed as fractions of the plot area,
    /// where the clip extends to the page, so that a marker can overhang an edge of the axes. Along a dimension placed
    /// in data the artist is clipped to the plot area as it is with `clip` true, so that data outside the limits of
    /// that axis is never drawn, and an artist in data along both dimensions is clipped to the plot area whatever its
    /// flag.
    pub fn clip_rect(&self, plot: Rect, page: Rect) -> Rect {
        let released = |dim: usize| !self.clip && self.coords[dim] == ArtistCoords::AxesFraction;
        let (left, right) = if released(0) {
            (page.x.min(plot.x), page.right().max(plot.right()))
        } else {
            (plot.x, plot.right())
        };
        let (top, bottom) = if released(1) {
            (page.y.min(plot.y), page.bottom().max(plot.bottom()))
        } else {
            (plot.y, plot.bottom())
        };
        Rect::new(left, top, right - left, bottom - top)
    }
}

/// Wraps every maximal run of consecutive items drawn for the same dense artist in an [`ItemKind::Dense`] group.
///
/// `items` are in final paint order, so the runs are exactly the stretches of the picture that a backend can replace
/// with a raster image without changing what covers what. In a 2D axes each dense artist yields one run; in a 3D axes
/// depth sorting can interleave the faces of a surface with the geometry of other artists, and each run is then
/// marked separately so that the back-to-front order survives rasterisation. Every group of one artist records that
/// artist's total cell count, not the size of the run.
pub(super) fn group_dense(items: Vec<Item>, dense: &BTreeMap<NodeId, u64>) -> Vec<Item> {
    if dense.is_empty() {
        return items;
    }
    let mut out: Vec<Item> = Vec::with_capacity(items.len());
    let mut run: Vec<Item> = Vec::new();
    let mut run_source: Option<NodeId> = None;
    let flush = |out: &mut Vec<Item>, run: &mut Vec<Item>, source: Option<NodeId>| {
        if let Some(source) = source
            && !run.is_empty()
        {
            out.push(Item {
                source: Some(source),
                kind: ItemKind::Dense {
                    cells: dense[&source],
                    items: std::mem::take(run),
                },
            });
        }
    };
    for item in items {
        let source = item.source.filter(|id| dense.contains_key(id));
        if source != run_source {
            flush(&mut out, &mut run, run_source);
            run_source = source;
        }
        if run_source.is_some() {
            run.push(item);
        } else {
            out.push(item);
        }
    }
    flush(&mut out, &mut run, run_source);
    out
}

/// Merges every maximal run of consecutive marker items of one artist that share an outline and an edge width into
/// one item holding their instances in order.
///
/// The compiler pushes one marker per item so that the depth sort of a 3D axes can order every marker among the
/// faces around it; afterwards the markers that the sort left together become one item, and in a 2D axes, where
/// nothing is sorted, an artist's markers are one item. No merge crosses another kind of item, so the order of
/// everything else is untouched.
pub(super) fn coalesce_markers(items: Vec<Item>) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::with_capacity(items.len());
    for item in items {
        if let ItemKind::Markers(markers) = &item.kind
            && let Some(last) = out.last_mut()
            && last.source == item.source
            && let ItemKind::Markers(run) = &mut last.kind
            && Arc::ptr_eq(&run.outline, &markers.outline)
            && run.edge_width == markers.edge_width
        {
            run.instances.extend(markers.instances.iter().copied());
            continue;
        }
        out.push(item);
    }
    out
}

/// Returns the mean of the depths of mapped samples.
fn mean_depth(samples: &[Sample]) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    samples.iter().map(|s| s.depth).sum::<f64>() / samples.len() as f64
}

/// Returns the depths of mapped samples, in order.
fn depths(samples: &[Sample]) -> Vec<f64> {
    samples.iter().map(|s| s.depth).collect()
}

/// Returns the plane fitted to the positions and depths of mapped samples: exact for the corners of a planar face
/// and for the vertices of a band at one height, the least-squares plane for a twisted face, and the constant plane
/// at the mean depth when the samples are collinear on the page.
fn face_plane(samples: &[Sample]) -> DepthPlane {
    let points: Vec<(Point, f64)> = samples.iter().map(|s| (s.position, s.depth)).collect();
    depth_plane(&points).unwrap_or_else(|| DepthPlane::constant(mean_depth(samples)))
}

/// Returns the positions of mapped samples, in order.
fn positions(samples: &[Sample]) -> Vec<Point> {
    samples.iter().map(|s| s.position).collect()
}

/// Splits a sequence of data points into runs of consecutive points that can be placed.
///
/// A point that cannot be placed — one that is not finite, or that falls off a logarithmic axis —
/// breaks the run, so the geometry drawn for one run never spans a break. Decimation is applied to
/// each run separately for the same reason.
fn mapped_runs(space: &Space, points: impl Iterator<Item = [f64; 3]>) -> Vec<Vec<Sample>> {
    let mut runs = vec![Vec::new()];
    for (i, p) in points.enumerate() {
        match space.sample(i, p) {
            Some(s) => runs.last_mut().expect("runs is never empty").push(s),
            None => {
                if !runs.last().expect("runs is never empty").is_empty() {
                    runs.push(Vec::new());
                }
            }
        }
    }
    runs.retain(|r| r.len() >= 2);
    runs
}

/// Maps every point of a series, dropping those that cannot be placed.
fn mapped_samples(space: &Space, points: impl Iterator<Item = [f64; 3]>) -> Vec<Sample> {
    points
        .enumerate()
        .filter_map(|(i, p)| space.sample(i, p))
        .collect()
}

/// The smallest square that markers are ever binned into, in points.
const MIN_MARKER_BIN_PT: f64 = 0.5;

/// Returns `rect` grown by `margin` on every side.
fn expand(rect: Rect, margin: f64) -> Rect {
    let margin = if margin.is_finite() && margin > 0.0 {
        margin
    } else {
        0.0
    };
    Rect::new(
        rect.x - margin,
        rect.y - margin,
        rect.width + 2.0 * margin,
        rect.height + 2.0 * margin,
    )
}

/// Returns whether a segment can paint inside `rect`, judged by its bounding box.
fn segment_meets(rect: Rect, a: Point, b: Point) -> bool {
    a.x.min(b.x) <= rect.right()
        && a.x.max(b.x) >= rect.x
        && a.y.min(b.y) <= rect.bottom()
        && a.y.max(b.y) >= rect.y
}

/// Splits a run into the stretches of it that can paint inside `clip`.
///
/// Artist geometry is drawn inside a group clipped to the axes, so a segment whose bounding box
/// misses the clip rectangle paints nothing. Dropping such segments therefore changes nothing on
/// the page, and it spends the whole decimation budget on the part of the series the reader can
/// see: zooming into a thousand points of a million draws those thousand in full.
fn visible_stretches(run: &[Sample], clip: Rect) -> Vec<Vec<Sample>> {
    let mut stretches: Vec<Vec<Sample>> = Vec::new();
    let mut current: Vec<Sample> = Vec::new();
    for pair in run.windows(2) {
        if segment_meets(clip, pair[0].position, pair[1].position) {
            if current.is_empty() {
                current.push(pair[0]);
            }
            current.push(pair[1]);
        } else if !current.is_empty() {
            stretches.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        stretches.push(current);
    }
    stretches
}

/// Thins the polyline of a run to the resolution of the view, leaving short runs untouched.
fn thin_polyline(run: Vec<Sample>, target: usize, clip: Rect) -> Vec<Vec<Sample>> {
    if run.len() <= target {
        return vec![run];
    }
    visible_stretches(&run, clip)
        .into_iter()
        .map(|stretch| decimate::largest_triangle_three_buckets(&stretch, target))
        .collect()
}

/// Thins a set of markers of width `size_pt` when there are more of them than the view can show.
///
/// Markers that cannot paint inside `clip` are dropped first, so that a zoomed-in view keeps every
/// marker it shows. The binning square is half the marker width, so a marker dropped from a square
/// is at least three-quarters covered by the marker kept there; the width used is the smallest a
/// marker of the artist takes, so no marker is dropped by a smaller one that fails to cover it.
fn thin_markers(samples: Vec<Sample>, target: usize, size_pt: f64, clip: Rect) -> Vec<Sample> {
    if samples.len() <= target {
        return samples;
    }
    let side = if size_pt.is_finite() && size_pt > 0.0 {
        (size_pt / 2.0).max(MIN_MARKER_BIN_PT)
    } else {
        MIN_MARKER_BIN_PT
    };
    let visible = expand(clip, if size_pt.is_finite() { size_pt } else { 0.0 });
    let samples: Vec<Sample> = samples
        .into_iter()
        .filter(|s| visible.contains(s.position))
        .collect();
    if samples.len() <= target {
        return samples;
    }
    decimate::bin(&samples, side)
}

/// Returns the stroke for a line style and its resolved colour, faded by the opacity of the line, or `None` when no
/// line is drawn: when it is hidden, has no colour or has an opacity of 0.
fn line_stroke(style: &LineStyle, colour: Option<Rgba>) -> Option<Stroke> {
    let shown = style.visible && style::unit_opacity(style.opacity) > 0.0;
    let colour = faded(colour.filter(|_| shown), style.opacity)?;
    let width = style::width_or(style.width_pt, 0.75);
    Some(paths::stroke(
        colour,
        width,
        style::dash_array(style.dash, width),
    ))
}

/// The longest a piece of a gradient segment may be, in points, unless the segment has [`MAX_GRADIENT_PIECES`]
/// pieces: a few device pixels at print resolution, so that the seams between pieces cannot be seen.
const MAX_GRADIENT_PIECE_PT: f64 = 1.0;

/// The most pieces one gradient segment is cut into: no colourmap holds more distinguishable colours than this along
/// one segment, and the bound keeps a very long segment from costing thousands of paths.
const MAX_GRADIENT_PIECES: usize = 256;

/// Returns the number of pieces of one colour into which a gradient segment `length` points long on the page is
/// cut, which depends on nothing else, so that a figure is reproducible and a larger figure is cut more finely.
///
/// The pieces are of equal length: a segment no longer than [`MAX_GRADIENT_PIECE_PT`] is one piece, and a longer
/// one is cut into the fewest pieces no longer than that, at most [`MAX_GRADIENT_PIECES`]. A segment of length
/// `L > 1` pt is then cut into `⌈L⌉` pieces of `L / ⌈L⌉ ≥ L / (L + 1) > 0.5` pt, so that no piece is shorter than
/// half a point unless its segment is a single piece.
fn gradient_pieces(length: f64) -> usize {
    if !(length.is_finite() && length > MAX_GRADIENT_PIECE_PT) {
        return 1;
    }
    // The length is finite and positive, and the cast saturates, so the clamp bounds any value.
    ((length / MAX_GRADIENT_PIECE_PT).ceil() as usize).clamp(1, MAX_GRADIENT_PIECES)
}

/// Returns the straight sRGB interpolation from `a` to `b` at `t`, alpha included.
fn mix(a: Rgba, b: Rgba, t: f64) -> Rgba {
    let t = t as f32;
    let at = |p: f32, q: f32| p + (q - p) * t;
    Rgba::new(at(a.r, b.r), at(a.g, b.g), at(a.b, b.b), at(a.a, b.a))
}

/// Returns whether a dash pattern, run from its start, is on (drawing) at `distance` along the line; a solid line,
/// whose pattern is empty, is on everywhere.
fn dash_on(dash: &[f64], distance: f64) -> bool {
    let period: f64 = dash.iter().sum();
    if !(period.is_finite() && period > 0.0) {
        return true;
    }
    let mut phase = distance.rem_euclid(period);
    for (k, &length) in dash.iter().enumerate() {
        if phase < length {
            return k % 2 == 0;
        }
        phase -= length;
    }
    true
}

/// The colours of one segment of a line drawn segment by segment.
#[derive(Clone, Copy)]
struct SegmentPaint {
    /// The colour at the segment's first point.
    from: Rgba,
    /// The colour at the segment's second point.
    to: Rgba,
    /// Whether the segment is a gradient between the two colours, cut into pieces of one colour by
    /// [`gradient_pieces`], rather than one stroke of the colour `from`.
    gradient: bool,
}

/// Draws the line of a series segment by segment: each segment of each run is one stroke, or a run of pieces when it
/// is a gradient, and in a 3D axes each piece is an item of its own, carrying the depths of its two ends and placed
/// in the painter's order by its own depth, so that a line passing through a surface is drawn behind it and in front
/// of it where it should be. `paint` gives the colours of the segment between two consecutive drawn points, or
/// `None` for a segment that is not drawn.
///
/// Each stroke keeps the cap, width and dash array of `template`, with a dash offset equal to its distance from the
/// start of its run, so that a dashed line keeps the rhythm of the same line drawn as one path. A corner between two
/// drawn segments, which one path would join with a round join, is filled with a disc of the line's width in the
/// colour at the corner, wherever the dash pattern is on there; the disc is painted before the segments in a 2D axes
/// and just behind them in a 3D axes, so that it shows only outside the two segments, where the join would be.
fn draw_segments(
    draw: &mut Draw,
    id: NodeId,
    runs: &[Vec<Sample>],
    template: &Stroke,
    paint: impl Fn(&Sample, &Sample) -> Option<SegmentPaint>,
) {
    let period: f64 = template.dash.iter().sum();
    let offset = |distance: f64| {
        if template.dash.is_empty() || !(period.is_finite() && period > 0.0) {
            0.0
        } else {
            distance.rem_euclid(period)
        }
    };
    let mut joins: Vec<(Sample, Rgba)> = Vec::new();
    let mut pieces: Vec<(Sample, Sample, Rgba, f64)> = Vec::new();
    for run in runs {
        let mut distance = 0.0;
        let mut previous: Option<Rgba> = None;
        for pair in run.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let length = (b.position.x - a.position.x).hypot(b.position.y - a.position.y);
            let segment = paint(&a, &b);
            if let (Some(corner), Some(_)) = (previous, segment)
                && dash_on(&template.dash, distance)
            {
                joins.push((a, corner));
            }
            if let Some(segment) = segment {
                let n = if segment.gradient {
                    gradient_pieces(length)
                } else {
                    1
                };
                // The ends of a piece are computed from the same parameter on either side, and the ends of the
                // segment are its points exactly, so that pieces meet without gap or overlap and a segment carries
                // exactly the depths of its points.
                let at = |j: usize| {
                    if j == 0 {
                        return a;
                    }
                    if j == n {
                        return b;
                    }
                    let t = j as f64 / n as f64;
                    Sample {
                        source_index: a.source_index,
                        position: Point::new(
                            a.position.x + (b.position.x - a.position.x) * t,
                            a.position.y + (b.position.y - a.position.y) * t,
                        ),
                        depth: a.depth + (b.depth - a.depth) * t,
                    }
                };
                for j in 0..n {
                    let colour = if segment.gradient {
                        mix(segment.from, segment.to, (j as f64 + 0.5) / n as f64)
                    } else {
                        segment.from
                    };
                    let start = distance + length * j as f64 / n as f64;
                    pieces.push((at(j), at(j + 1), colour, start));
                }
            }
            previous = segment.map(|segment| segment.to);
            distance += length;
        }
    }
    for (corner, colour) in joins {
        let mut b = PathBuilder::new();
        b.circle(corner.position, template.width / 2.0);
        let item = paths::item(id, b.finish(), Some(paths::fill(colour)), None);
        let depth = corner.depth - EDGE_DEPTH_LIFT;
        draw.push_at(depth, item, || Depth::Plane(DepthPlane::constant(depth)));
    }
    for (a, b, colour, start) in pieces {
        let mut builder = PathBuilder::new();
        builder.polyline(&[a.position, b.position], false);
        let stroke = Stroke {
            colour,
            dash_offset: offset(start),
            ..template.clone()
        };
        let item = paths::item(id, builder.finish(), None, Some(stroke));
        draw.push_at((a.depth + b.depth) / 2.0, item, || {
            Depth::Vertices(vec![a.depth, b.depth])
        });
    }
}

/// Draws a series: the line through its placeable points, when it draws one, followed by its markers.
///
/// The line of each run is thinned by [`decimate::largest_triangle_three_buckets`] and the markers by
/// [`decimate::bin`], so a series far denser than the plot rectangle can resolve costs only what the view can show;
/// a thinned segment joins two kept points, and every colour is read at the source index of its point or segment.
///
/// A line of one colour in a 2D axes is one stroked path with a subpath per run, exactly as the line that a series
/// replaced. Any other line is drawn segment by segment by [`draw_segments`]: a colour-mapped line with one colour
/// value per point strokes each segment as a gradient between the colours of its two points, one with a value per
/// segment strokes each segment in the colour of its value (a thinned segment in that of the first source segment it
/// replaces, the one leaving its first point), and every line of a 3D axes is depth-ordered segment by segment.
///
/// The colour of the series is its line colour (`primary`), which an automatic marker face or edge follows: with a
/// colour-mapped line and one value per point, the colour of each point. A colourmapped marker face or edge takes the
/// colour of its point's value, and without colour data the colour of the series. A point whose colour value the
/// scale draws nothing for (a non-finite value under the default transparent policy) is not drawn: it has no marker,
/// and it breaks the line, so neither segment that meets it is drawn. The markers are drawn when
/// they are visible, each with its visible face and its visible edge, faded by the opacity of that part; the edge is
/// stroked solid at its own width. The opacity of the line fades the line alone, and not the markers that follow its
/// colour.
fn draw_series(
    draw: &mut Draw,
    series: &Series,
    points: Points,
    sizes: Option<&[f64]>,
    colours: Option<SeriesColours>,
    primary: Paint,
) {
    // The data stage lets colour data through only with a colour scale to map it.
    let scale = series.colour_scale.and_then(|id| draw.scales.get(id));
    let map_all = |values: &[f64]| -> Vec<Option<Rgba>> {
        values
            .iter()
            .map(|&value| scale.and_then(|scale| scale.colour(value)))
            .collect()
    };
    let (point_colours, segment_colours) = match colours {
        Some(SeriesColours::PerPoint(values)) => (Some(map_all(values)), None),
        Some(SeriesColours::PerSegment(values)) => (None, Some(map_all(values))),
        None => (None, None),
    };
    let own = primary.single(style::viridis_middle());
    let mapped_line = series.line.colour == ColourSpec::Colourmapped;
    // The colour of the series at a point, which an automatic marker colour follows.
    let series_colour = |i: usize| match &point_colours {
        Some(colours) if mapped_line => colours[i],
        _ => own,
    };
    // The colour of the face or the edge of the marker at a point, faded by the opacity of the part.
    let part = |shown: Option<ColourSpec>, opacity: f64, i: usize| {
        let colour = match shown? {
            ColourSpec::Auto => series_colour(i),
            ColourSpec::Colourmapped => match &point_colours {
                Some(colours) => colours[i],
                None => series_colour(i),
            },
            ColourSpec::Rgba { colour } => Some(style::ir_colour(colour)),
        };
        style::marker_part(colour, opacity)
    };
    // A point whose colour the scale draws nothing for cannot be placed, so it breaks the line as a gap does.
    let at = |i: usize| match &point_colours {
        Some(colours) if colours[i].is_none() => [f64::NAN; 3],
        _ => points.get(i),
    };

    if let Some(base) = series.fill_base() {
        let fill = match style::resolve(series.fill.shown_colour(), Paint::Fixed(own)) {
            Paint::Fixed(colour) => colour,
            // A colourmapped fill is invalid, because the area under the line has no value to look a colour up by;
            // it is drawn as an automatic one, in the colour of the series.
            Paint::Colourmapped => own,
        };
        let fill = faded(fill, series.fill.opacity);
        if let (Some(fill), Space::TwoD(plane)) = (fill, &draw.space) {
            let runs = fill_runs(plane, &points, at, base, draw.target, draw.clip);
            let runs = follow_fraction_angle(&draw.space, series, &points, runs);
            let mut b = PathBuilder::new();
            for run in &runs {
                let (Some(first), Some(last)) = (run.first(), run.last()) else {
                    continue;
                };
                let mut polygon = positions(run);
                polygon.push(base_point(
                    plane,
                    points.get(last.source_index)[0],
                    base,
                    draw.clip,
                ));
                polygon.push(base_point(
                    plane,
                    points.get(first.source_index)[0],
                    base,
                    draw.clip,
                ));
                b.polyline(&polygon, true);
            }
            draw.push(
                0.0,
                paths::item(series.id, b.finish(), Some(paths::fill(fill)), None),
            );
        }
    }

    let mut drawn: Vec<Sample> = Vec::new();
    // The width and dashes of the line, whose colours follow.
    if let Some(template) = line_stroke(&series.line, Some(Rgba::BLACK)) {
        let fade = |colour: Option<Rgba>| faded(colour, series.line.opacity);
        let clip = expand(draw.clip, template.width);
        let runs: Vec<Vec<Sample>> = mapped_runs(&draw.space, (0..points.len()).map(at))
            .into_iter()
            .flat_map(|run| thin_polyline(run, draw.target, clip))
            .collect();
        drawn.extend(runs.iter().flatten().copied());
        let runs = follow_fraction_angle(&draw.space, series, &points, runs);
        let solid = |colour: Option<Rgba>| {
            fade(colour).map(|colour| SegmentPaint {
                from: colour,
                to: colour,
                gradient: false,
            })
        };
        match (&point_colours, &segment_colours) {
            (Some(colours), _) if mapped_line => {
                draw_segments(draw, series.id, &runs, &template, |a, b| {
                    Some(SegmentPaint {
                        from: fade(colours[a.source_index])?,
                        to: fade(colours[b.source_index])?,
                        gradient: true,
                    })
                });
            }
            (_, Some(colours)) if mapped_line => {
                draw_segments(draw, series.id, &runs, &template, |a, _| {
                    solid(colours[a.source_index])
                });
            }
            _ if draw.space.is_3d() => {
                draw_segments(draw, series.id, &runs, &template, |_, _| solid(own));
            }
            _ => {
                if let Some(colour) = fade(own) {
                    let mut b = PathBuilder::new();
                    for run in &runs {
                        b.polyline(&positions(run), false);
                    }
                    let stroke = Stroke { colour, ..template };
                    draw.push(0.0, paths::item(series.id, b.finish(), None, Some(stroke)));
                }
            }
        }
    }
    if series.draws_markers() {
        let outline = style::marker_outline(series.marker.shape);
        let edge_width = style::marker_edge_width(&series.marker);
        let (face, edge) = (series.marker.face, series.marker.edge);
        let size_at = |i: usize| sizes.map_or(series.marker.size_pt, |sizes| sizes[i]);
        let samples = mapped_samples(&draw.space, (0..points.len()).map(at));
        let smallest = samples
            .iter()
            .map(|s| size_at(s.source_index))
            .filter(|v| v.is_finite() && *v > 0.0)
            .fold(f64::INFINITY, f64::min);
        let samples = thin_markers(samples, draw.target, smallest, draw.clip);
        for s in &samples {
            let i = s.source_index;
            let instance = style::marker_instance_coloured(
                &outline,
                style::MarkerPlace {
                    position: s.position,
                    size: size_at(i),
                    depth: s.depth,
                    source_index: i,
                },
                part(face.shown_colour(), face.opacity, i),
                part(edge.shown_colour(), edge.opacity, i),
                1.0,
            );
            draw.push(
                s.depth,
                instance
                    .map(|instance| style::marker_item(series.id, &outline, edge_width, instance)),
            );
        }
        drawn.extend(samples);
    }
    draw.record(series.id, drawn);
}

/// Returns the runs of a filled series through which its fill is drawn: the runs of its line, thinned exactly as the
/// line thins them when the plot area is not too dense for them, so that the fill and the line share their points.
///
/// A run too dense for the plot area is cut into the stretches whose fill can paint inside `clip` (judged by the
/// bounding box of each segment together with its two points on the base) and each stretch is thinned as the line
/// is. The line cuts a dense run only where its segments leave the clip, which would leave the fill beneath a part
/// of the line above the plot area undrawn; the fill keeps every segment whose strip down to the base is seen.
fn fill_runs(
    plane: &Plane,
    points: &Points,
    at: impl Fn(usize) -> [f64; 3],
    base: f64,
    target: usize,
    clip: Rect,
) -> Vec<Vec<Sample>> {
    let space = Space::TwoD(*plane);
    mapped_runs(&space, (0..points.len()).map(at))
        .into_iter()
        .flat_map(|run| {
            if run.len() <= target {
                return vec![run];
            }
            let foot = |s: &Sample| base_point(plane, points.get(s.source_index)[0], base, clip);
            let mut stretches: Vec<Vec<Sample>> = Vec::new();
            let mut current: Vec<Sample> = Vec::new();
            for pair in run.windows(2) {
                let (a, b) = (pair[0].position, pair[1].position);
                let (fa, fb) = (foot(&pair[0]), foot(&pair[1]));
                let meets = segment_meets(clip, a, b)
                    || segment_meets(clip, fa, fb)
                    || segment_meets(clip, a, fb)
                    || segment_meets(clip, fa, b);
                if meets {
                    if current.is_empty() {
                        current.push(pair[0]);
                    }
                    current.push(pair[1]);
                } else if !current.is_empty() {
                    stretches.push(std::mem::take(&mut current));
                }
            }
            if !current.is_empty() {
                stretches.push(current);
            }
            stretches
                .into_iter()
                .map(|stretch| decimate::largest_triangle_three_buckets(&stretch, target))
                .collect()
        })
        .collect()
}

/// Returns the page point of the base of a fill at the data value `x`: the point (x, base), with a base that a
/// logarithmic y axis cannot place at the low edge of the plot area, as the base of bars and stairs is. In polar axes
/// a base on the centre side of the radial limits lies at the edge of the plot region nearest the centre, so that a
/// base at or below the lower limit closes the fill at the centre rather than reflecting through it; in Cartesian
/// axes the base is held within the clamping bounds of the plane, so that a distant base stays a reasonable number.
fn base_point(plane: &Plane, x: f64, base: f64, clip: Rect) -> Point {
    let along = plane.x.to_figure(x);
    let level = if plane.y.log && base <= 0.0 {
        plane.y.to_figure(plane.y.min)
    } else {
        plane.y.to_figure(base)
    };
    let bounds = plane.bounds(clip);
    let level = if plane.is_polar() {
        level.max(bounds.y)
    } else {
        level.clamp(bounds.y, bounds.bottom())
    };
    plane.place(Point::new(along, level))
}

/// Returns the runs of a series in polar axes whose x values are fractions of the sector, with every segment
/// followed round the centre, and any other runs as they are.
///
/// A fraction of the sector names a place in the plot region rather than a data point, so a horizontal reference line
/// (`hline`), which runs from fraction 0 to fraction 1 at one radius, is the arc of that radius across the sector, as
/// a horizontal line across a Cartesian plot area is, rather than the chord between its ends. The vertices added
/// between two points carry the source index of the first, and are not recorded as drawn points.
fn follow_fraction_angle(
    space: &Space,
    series: &Series,
    points: &Points,
    runs: Vec<Vec<Sample>>,
) -> Vec<Vec<Sample>> {
    let Space::TwoD(plane) = space else {
        return runs;
    };
    if !plane.is_polar() || series.x_coords != ArtistCoords::AxesFraction {
        return runs;
    }
    runs.into_iter()
        .map(|run| {
            let mut followed: Vec<Sample> = Vec::with_capacity(run.len());
            for pair in run.windows(2) {
                let ends = [pair[0], pair[1]].map(|s| {
                    let p = points.get(s.source_index);
                    plane.axis_coords([p[0], p[1]])
                });
                let [Some(a), Some(b)] = ends else {
                    followed.push(pair[0]);
                    continue;
                };
                let outline = plane.outline(&[a, b], false);
                let last = outline.len().saturating_sub(1);
                followed.extend(outline[..last].iter().map(|&position| Sample {
                    position,
                    ..pair[0]
                }));
            }
            followed.extend(run.last().copied());
            followed
        })
        .collect()
}

/// Returns the finite range of a field's values.
fn field_range(values: &[f64]) -> Option<(f64, f64)> {
    let (lo, hi) = values
        .iter()
        .filter(|v| v.is_finite())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(*v), hi.max(*v))
        });
    (lo <= hi).then_some((lo, hi))
}

/// Returns the finite positive range of a field's values, over which a logarithmic norm places levels.
fn positive_field_range(values: &[f64]) -> Option<(f64, f64)> {
    let positive: Vec<f64> = values.iter().copied().filter(|v| *v > 0.0).collect();
    field_range(&positive)
}

/// Returns the contour levels of an artist for a field spanning `[zmin, zmax]`, sorted and without duplicates.
///
/// Automatic levels are spaced linearly, or, when `log_range` holds the positive range of the field under a
/// logarithmic norm, logarithmically within it (see [`contour::auto_log_levels`]).
pub(super) fn contour_levels(
    levels: &Levels,
    zmin: f64,
    zmax: f64,
    log_range: Option<(f64, f64)>,
) -> Vec<f64> {
    let mut out = match (levels, log_range) {
        (Levels::Auto { count }, None) => {
            contour::auto_levels(zmin, zmax, (*count).max(1) as usize)
        }
        (Levels::Auto { count }, Some((lo, hi))) => {
            contour::auto_log_levels(lo, hi, (*count).max(1) as usize)
        }
        (Levels::Explicit { values }, _) => {
            values.iter().copied().filter(|v| v.is_finite()).collect()
        }
    };
    out.sort_by(f64::total_cmp);
    out.dedup();
    out
}

/// The number of automatic levels of a contour without levels of its own whose colour scale offers none.
const AUTOMATIC_CONTOUR_LEVELS: u32 = 10;

/// Draws the bands and isolines of a contour, each when it is visible and faded by its own opacity; an opacity of 0
/// draws nothing.
///
/// A contour without levels of its own takes them from its colour scale (see [`ResolvedScale::contour_levels`]), and
/// otherwise draws ten automatic levels, which a scale with a logarithmic norm spaces logarithmically over the positive
/// values of the field. A band is coloured by the middle of its range within the field, geometric under a logarithmic
/// norm when the range is positive, and an isoline by its level, except for the levels a contour takes from an indexed or categorical scale: those lie
/// between entries, so a band takes the entry of the whole number it holds and an isoline the entry of the band
/// below it. A colourmapped colour of a contour that names no usable scale takes the middle of viridis.
fn draw_contour(draw: &mut Draw, c: &Contour, grid: &GridRef) {
    let Some((zmin, zmax)) = field_range(grid.z) else {
        return;
    };
    let fill_opacity = style::unit_opacity(c.fill.opacity);
    // A fixed colour on the bands is invalid, because each takes the colour of its level; it is drawn as a
    // colourmapped one.
    let filled = style::resolve(c.fill.shown_colour(), Paint::Colourmapped) != Paint::Fixed(None);
    let scale: Option<&ResolvedScale> = c.colour_scale.and_then(|id| draw.scales.get(id));
    let from_scale = match &c.levels {
        Some(_) => None,
        None => scale.and_then(ResolvedScale::contour_levels),
    };
    // Levels between the entries of an indexed or categorical scale, of which each band holds one whole number.
    let between_entries = from_scale.is_some() && scale.is_some_and(ResolvedScale::is_index_mapped);
    let log = scale.is_some_and(|scale| scale.norm() == ColourScaleNorm::Log);
    let log_range = if log {
        positive_field_range(grid.z)
    } else {
        None
    };
    let levels = match (&c.levels, from_scale) {
        (Some(levels), _) => contour_levels(levels, zmin, zmax, log_range),
        (None, Some(levels)) => {
            contour_levels(&Levels::Explicit { values: levels }, zmin, zmax, log_range)
        }
        (None, None) => contour_levels(
            &Levels::Auto {
                count: AUTOMATIC_CONTOUR_LEVELS,
            },
            zmin,
            zmax,
            log_range,
        ),
    };
    let mapped = |value: f64| match scale {
        Some(scale) => scale.colour(value),
        None => Some(style::viridis_middle()),
    };
    let plane = match c.placement {
        ContourPlacement::Plane { z: Some(z) } => z,
        _ => draw.low[2],
    };
    if filled && fill_opacity > 0.0 {
        for (lo, hi) in contour::band_edges(&levels, zmin, zmax) {
            let (low, high) = (lo.max(zmin), hi.min(zmax));
            // Under a logarithmic norm a band of positive values is coloured by its geometric middle, which is the
            // middle of its span on the scale.
            let mid = if log && low > 0.0 {
                (low * high).sqrt()
            } else {
                (low + high) / 2.0
            };
            let value = if between_entries { mid.round() } else { mid };
            let Some(colour) = mapped(value) else {
                continue;
            };
            let mut b = PathBuilder::new();
            let mut mapped_all: Vec<Sample> = Vec::new();
            for polygon in contour::isobands(grid, lo, hi) {
                let mapped: Option<Vec<Sample>> = polygon
                    .iter()
                    .enumerate()
                    .map(|(i, q)| draw.space.sample(i, [q[0], q[1], plane]))
                    .collect();
                let Some(mapped) = mapped else { continue };
                b.polyline(&positions(&mapped), true);
                mapped_all.extend(mapped);
            }
            let fill = paths::fill(colour.with_alpha_factor(fill_opacity as f32));
            let item = paths::item(c.id, b.finish(), Some(fill), None);
            draw.push_at(mean_depth(&mapped_all), item, || {
                Depth::Plane(face_plane(&mapped_all))
            });
        }
    }
    let line_paint = style::resolve(c.line.shown_colour(), Paint::Colourmapped);
    let line_colour = |level: f64| match line_paint {
        Paint::Fixed(colour) => colour,
        Paint::Colourmapped => mapped(if between_entries { level - 0.5 } else { level }),
    };
    for level in levels {
        let Some(stroke) = line_stroke(&c.line, line_colour(level)) else {
            continue;
        };
        let z = match c.placement {
            ContourPlacement::AtLevel => level,
            ContourPlacement::Plane { .. } => plane,
        };
        let mut b = PathBuilder::new();
        for polyline in contour::isolines(grid, level) {
            let points = polyline.points.iter().map(|q| [q[0], q[1], z]);
            let runs = mapped_runs(&draw.space, points);
            let closed =
                polyline.closed && runs.len() == 1 && runs[0].len() == polyline.points.len();
            for run in runs {
                let pts = positions(&run);
                if draw.space.is_3d() {
                    let mut single = PathBuilder::new();
                    single.polyline(&pts, closed);
                    let item = paths::item(c.id, single.finish(), None, Some(stroke.clone()));
                    draw.push_at(mean_depth(&run), item, || Depth::Vertices(depths(&run)));
                } else {
                    b.polyline(&pts, closed);
                }
            }
        }
        if !b.is_empty() {
            draw.push(0.0, paths::item(c.id, b.finish(), None, Some(stroke)));
        }
    }
}

/// Draws one arrow per quiver vector whose base and components are finite.
fn draw_quiver(
    draw: &mut Draw,
    q: &Quiver,
    points: Points,
    vectors: Points,
    scale: f64,
    primary: Paint,
) {
    let colour = primary.single(style::viridis_middle());
    let style = LineStyle {
        dash: DashStyle::Solid,
        ..q.line
    };
    let Some(stroke) = line_stroke(&style, colour) else {
        return;
    };
    let head = if q.head_fraction.is_finite() && q.head_fraction >= 0.0 {
        q.head_fraction
    } else {
        0.3
    };
    for i in 0..points.len() {
        let (base, v) = (points.get(i), vectors.get(i));
        if !base.iter().chain(&v).all(|c| c.is_finite()) {
            continue;
        }
        let tip = [0, 1, 2].map(|a| base[a] + scale * v[a]);
        let arrow = match draw.space {
            Space::TwoD(_) => {
                let (Some((b, _)), Some((t, _))) = (draw.space.map(base), draw.space.map(tip))
                else {
                    continue;
                };
                let a = quiver::arrow([b.x, b.y, 0.0], [t.x - b.x, t.y - b.y, 0.0], 1.0, head);
                let at = |p: [f64; 3]| Some((Point::new(p[0], p[1]), 0.0));
                [
                    at(a.shaft[0]),
                    at(a.shaft[1]),
                    at(a.head[0]),
                    at(a.head[1]),
                    at(a.head[2]),
                ]
            }
            Space::ThreeD(projector) => {
                let (nb, nt) = (projector.normalise(base), projector.normalise(tip));
                let a = quiver::arrow(nb, [0, 1, 2].map(|k| nt[k] - nb[k]), 1.0, head);
                [a.shaft[0], a.shaft[1], a.head[0], a.head[1], a.head[2]]
                    .map(|p| projector.project(p))
            }
        };
        let Some(arrow) = arrow.into_iter().collect::<Option<Vec<_>>>() else {
            continue;
        };
        let mut b = PathBuilder::new();
        b.polyline(&[arrow[0].0, arrow[1].0], false);
        b.polyline(&[arrow[2].0, arrow[3].0, arrow[4].0], false);
        let key = (arrow[0].1 + arrow[1].1) / 2.0;
        let item = paths::item(q.id, b.finish(), None, Some(stroke.clone()));
        draw.push_at(key, item, || {
            Depth::Vertices(arrow.iter().map(|(_, depth)| *depth).collect())
        });
    }
}

/// Returns the physical x and y coordinates of grid node `(i, j)`.
fn node_xy(grid: &GridRef, i: usize, j: usize) -> [f64; 2] {
    match grid.coords {
        Coords::Rectilinear { x, y } => [x[i], y[j]],
        Coords::Curvilinear { x, y } => [x[j * grid.nx + i], y[j * grid.nx + i]],
    }
}

/// The alpha arrays of a surface, one value per node of its field, for its faces and for their edges.
#[derive(Clone, Copy)]
struct SurfaceAlpha<'a> {
    face: Option<&'a [f64]>,
    edge: Option<&'a [f64]>,
}

/// Returns the alpha of a face from an alpha array at the nodes of its four corners: the mean of the four values,
/// each clamped to `[0, 1]`, or 0 when any of them is not finite, so that the face is transparent; a surface without
/// such an array is opaque, with an alpha of 1.
fn corner_alpha(alpha: Option<&[f64]>, corners: [usize; 4]) -> f64 {
    let Some(alpha) = alpha else {
        return 1.0;
    };
    let values = corners.map(|k| alpha[k]);
    if values.iter().any(|value| !value.is_finite()) {
        return 0.0;
    }
    values
        .iter()
        .map(|value| value.clamp(0.0, 1.0))
        .sum::<f64>()
        / 4.0
}

/// Draws one flat face per grid cell of a surface, and records how many faces it drew.
///
/// The alpha of the fill of a face is the alpha of its colour multiplied by its face alpha (see [`corner_alpha`])
/// and by the opacity of the face, and the alpha of its edge likewise by its edge alpha and the opacity of the edge. A
/// fill or an edge that is hidden, or whose alpha and opacity multiply to 0, is not drawn, and a face with neither is
/// not drawn at all; a surface without alpha arrays and with both opacities 1 is drawn in exactly the colours it names.
/// Edges are drawn solid, whatever their dash pattern.
///
/// In a 2D axes a face is one item carrying its fill and its edge. In a 3D axes the two are separate items, the
/// fill and then the edge, both on the plane fitted to the projected corners of the face pushed back by
/// [`FACE_DEPTH_BIAS`] and sorted at the mean corner depth less the bias, so that lines and markers lying on the
/// surface are painted, and depth-tested, in front of it. The edge is a ring filled with the edge colour between
/// the face's outline and the outline moved half the edge width inwards ([`polygon::inset`]), so that it never
/// spills over the neighbouring faces: the painter's order and the depth test then agree along every fold, and the
/// rings of two neighbours meet to make an edge of the full width. A face whose outline has no inset (one seen
/// edge-on, or too small for its edge) is stroked instead. A face counts once however many items it is.
fn draw_surface(
    draw: &mut Draw,
    s: &Surface,
    grid: &GridRef,
    colours: Option<&[f64]>,
    alpha: SurfaceAlpha,
) {
    let values = colours.unwrap_or(grid.z);
    let scale: Option<&ResolvedScale> = s.colour_scale.and_then(|id| draw.scales.get(id));
    let first_corner = scale.is_some_and(ResolvedScale::is_index_mapped);
    let width = style::width_or(s.edge.width_pt, 0.5);
    let face_opacity = style::unit_opacity(s.face.opacity);
    let edge_opacity = style::unit_opacity(s.edge.opacity);
    let mut faces: u64 = 0;
    for j in 0..grid.ny - 1 {
        for i in 0..grid.nx - 1 {
            let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let index = |(ci, cj): (usize, usize)| cj * grid.nx + ci;
            if corners
                .iter()
                .any(|c| grid.z[index(*c)].is_nan() || values[index(*c)].is_nan())
            {
                continue;
            }
            // The mean of indices is not an index, so through an indexed or categorical scale a face takes the
            // value of its first corner.
            let value = if first_corner {
                values[index(corners[0])]
            } else {
                corners.iter().map(|c| values[index(*c)]).sum::<f64>() / 4.0
            };
            let mapped: Option<Vec<Sample>> = corners
                .iter()
                .enumerate()
                .map(|(k, &(ci, cj))| {
                    let [x, y] = node_xy(grid, ci, cj);
                    draw.space.sample(k, [x, y, grid.z[index((ci, cj))]])
                })
                .collect();
            let Some(mapped) = mapped else { continue };
            let paint = |shown: Option<ColourSpec>| match style::resolve(shown, Paint::Colourmapped)
            {
                Paint::Fixed(c) => c,
                Paint::Colourmapped => match scale {
                    Some(scale) => scale.colour(value),
                    None => Some(style::viridis_middle()),
                },
            };
            let nodes = corners.map(index);
            let face_factor = corner_alpha(alpha.face, nodes) * face_opacity;
            let edge_factor = corner_alpha(alpha.edge, nodes) * edge_opacity;
            let fill = paint(s.face.shown_colour())
                .filter(|_| face_factor > 0.0)
                .map(|c| paths::fill(c.with_alpha_factor(face_factor as f32)));
            let stroke = paint(s.edge.shown_colour())
                .filter(|_| edge_factor > 0.0)
                .map(|c| paths::stroke(c.with_alpha_factor(edge_factor as f32), width, Vec::new()));
            let mut b = PathBuilder::new();
            b.polyline(&positions(&mapped), true);
            let segments = b.finish();
            let mean = mean_depth(&mapped);
            let drawn = if draw.space.is_3d() {
                let plane = face_plane(&mapped).pushed_back(FACE_DEPTH_BIAS);
                let key = mean - FACE_DEPTH_BIAS;
                let mut drawn = false;
                if let Some(fill) = fill {
                    let item = paths::item(s.id, segments.clone(), Some(fill), None);
                    drawn |= draw.push_at(key, item, || Depth::Plane(plane));
                }
                if let Some(stroke) = stroke {
                    let corners = positions(&mapped);
                    let lifted = plane.pushed_back(-EDGE_DEPTH_LIFT);
                    let item = match polygon::inset(&corners, stroke.width / 2.0) {
                        Some(inner) => {
                            let mut ring = PathBuilder::new();
                            ring.polyline(&corners, true);
                            let mut reversed = inner;
                            reversed.reverse();
                            ring.polyline(&reversed, true);
                            paths::item(s.id, ring.finish(), Some(paths::fill(stroke.colour)), None)
                        }
                        None => paths::item(s.id, segments, None, Some(stroke)),
                    };
                    drawn |= draw.push_at(key + EDGE_DEPTH_LIFT, item, || Depth::Plane(lifted));
                }
                drawn
            } else {
                draw.push(mean, paths::item(s.id, segments, fill, stroke))
            };
            if drawn {
                faces += 1;
            }
        }
    }
    if faces > 0 {
        *draw.dense.entry(s.id).or_default() += faces;
    }
}

/// The largest distance, as a fraction of the extent of an axis, at which the plane of an image still counts as
/// lying on a face of the box of a 3D axes.
const FACE_TOLERANCE: f64 = 1e-9;

/// Returns the depth at which a 3D axes sorts an image whose plane lies on a face of its box, or `None` when the
/// plane lies inside or beyond the box and the image is sorted at the mean depth of its corners.
///
/// Everything inside the box is in front of a back plane of the view and behind a front face, so an image on a back
/// plane is keyed at `−∞`, before every other primitive of the axes, and one on a front face at `+∞`, after every
/// other primitive; every other depth is finite. The depth sort is stable, so several images on faces keep their
/// artist order among themselves. The plane lies on a face when its coordinate along the third axis, normalised
/// into the box, is within [`FACE_TOLERANCE`] of −0.5 or 0.5: an absent offset is the lower limit itself and an
/// explicit offset equal to a manual limit matches exactly, while an explicit offset to which automatic limits were
/// rounded can differ from the limit by floating-point noise, because the rounding computes the limit as a
/// multiple of the tick step, and the tolerance admits it.
fn face_depth(projector: &Projector, third: usize, offset: f64) -> Option<f64> {
    let mut p = projector.lo;
    p[third] = offset;
    let u = projector.normalise(p)[third];
    let on_min = (u + 0.5).abs() <= FACE_TOLERANCE;
    let on_max = (u - 0.5).abs() <= FACE_TOLERANCE;
    if !(on_min || on_max) {
        return None;
    }
    let back_is_min = matches!(
        back_planes(&projector.camera)[third],
        BoxFace::XMin | BoxFace::YMin | BoxFace::ZMin
    );
    Some(if on_min == back_is_min {
        f64::NEG_INFINITY
    } else {
        f64::INFINITY
    })
}

/// Computes the transform of the pixel space `[0, nx] × [0, ny]` of an image into figure space, the key at which
/// the image is sorted in 3D, and the plane of its depth over pixel space in 3D.
///
/// The columns run along the first axis of the plane and the rows along the second, between the pixel edges of the
/// placement; the coordinate along the third axis is the offset of the plane, or the lower limit of that axis when
/// it has none, and a 2D axes ignores it. The four corners are mapped through the axes, which is affine on the
/// linear axes of the plane, so the transform follows from three of them, and so does the plane of the depth, which
/// reproduces the depth of every corner. An image whose plane lies on a face of the box is sorted at the sentinel
/// of [`face_depth`] and keeps that plane; an image inside the box is sorted at the mean depth of its corners less
/// [`FACE_DEPTH_BIAS`], with its plane pushed back by the same, so that markers and lines lying on it are painted,
/// and depth-tested, in front of it. Returns `None` when a corner cannot be placed.
fn place_image(draw: &Draw, image: &ImageData) -> Option<(Transform, f64, Option<DepthPlane>)> {
    let [columns, rows] = image.plane_dims();
    let third = image.offset_dim();
    let (x0, x1) = image::edges(image.placement.columns, image.nx);
    let (y0, y1) = image::edges(image.placement.rows, image.ny);
    let offset = image.placement.plane.offset().unwrap_or(draw.low[third]);
    let corner = |x: f64, y: f64| {
        let mut p = [0.0; 3];
        p[columns] = x;
        p[rows] = y;
        p[third] = offset;
        draw.space.map(p)
    };
    let (origin, d0) = corner(x0, y0)?;
    let (along_columns, d1) = corner(x1, y0)?;
    let (along_rows, d2) = corner(x0, y1)?;
    let (_, d3) = corner(x1, y1)?;
    let (nx, ny) = (image.nx as f64, image.ny as f64);
    let transform = Transform {
        a: (along_columns.x - origin.x) / nx,
        b: (along_columns.y - origin.y) / nx,
        c: (along_rows.x - origin.x) / ny,
        d: (along_rows.y - origin.y) / ny,
        e: origin.x,
        f: origin.y,
    };
    let mean = (d0 + d1 + d2 + d3) / 4.0;
    let (key, plane) = match draw.space {
        Space::ThreeD(projector) => {
            let plane = DepthPlane {
                a: (d1 - d0) / nx,
                b: (d2 - d0) / ny,
                c: d0,
            };
            match face_depth(projector, third, offset) {
                Some(sentinel) => (sentinel, Some(plane)),
                None => (
                    mean - FACE_DEPTH_BIAS,
                    Some(plane.pushed_back(FACE_DEPTH_BIAS)),
                ),
            }
        }
        Space::TwoD(_) => (mean, None),
    };
    Some((transform, key, plane))
}

/// The shortest distance on the page, in points, between two lattice lines of an image drawn through a mesh.
const MIN_LATTICE_CELL_PT: f64 = 1.0;

/// Returns whether each axis of a space is logarithmic; a 2D axes draws nothing along z.
fn logarithmic_axes(space: &Space) -> [bool; 3] {
    match space {
        Space::TwoD(plane) => [plane.x.log, plane.y.log, false],
        Space::ThreeD(projector) => projector.log,
    }
}

/// Returns whether the plane of an image cannot be placed affinely, so that the image is drawn through a mesh: when
/// an axis of its plane is logarithmic, or the axes is polar, cylindrical or spherical.
fn plane_is_warped(space: &Space, image: &ImageData) -> bool {
    match space {
        Space::TwoD(plane) if plane.is_polar() => return true,
        Space::ThreeD(projector) if projector.stage.is_curved() => return true,
        _ => {}
    }
    let log = logarithmic_axes(space);
    image.plane_dims().iter().any(|&dim| log[dim])
}

/// Chooses the pixel edges at which the lattice of an image has lines along one axis of its plane.
///
/// `page` gives the page position of every pixel edge `0..=n`. Along a linear axis (`log` false) only the outer edges
/// are needed. Along a logarithmic axis every edge is kept, except that an edge lying less than
/// [`MIN_LATTICE_CELL_PT`] from the last edge kept is dropped, and the last edge is always kept (in place of the edge
/// before it when the two lie too close), so that no lattice cell is shorter than a point and the number of lines is
/// bounded by the page rather than by the image.
fn lattice_edges(n: usize, log: bool, page: impl Fn(usize) -> Point) -> Vec<f64> {
    if !log || n < 2 {
        return vec![0.0, n as f64];
    }
    let apart = |a: Point, b: Point| (b.x - a.x).hypot(b.y - a.y);
    thin_edges(n, |a, b| apart(page(a), page(b)))
}

/// Chooses, among the pixel edges `0..=n` along one axis of the plane of an image, those at which its lattice has
/// lines: every edge, except that an edge lying less than [`MIN_LATTICE_CELL_PT`] from the last edge kept, by the
/// distance `apart` gives between two edges, is dropped, and the last edge is always kept (in place of the edge before
/// it when the two lie too close).
fn thin_edges(n: usize, apart: impl Fn(usize, usize) -> f64) -> Vec<f64> {
    if n < 2 {
        return vec![0.0, n as f64];
    }
    let mut kept = vec![0usize];
    for k in 1..n {
        if apart(*kept.last().expect("kept is not empty"), k) >= MIN_LATTICE_CELL_PT {
            kept.push(k);
        }
    }
    if kept.len() > 1 && apart(*kept.last().expect("kept is not empty"), n) < MIN_LATTICE_CELL_PT {
        kept.pop();
    }
    kept.push(n);
    kept.into_iter().map(|k| k as f64).collect()
}

/// The number of positions across the other direction of the plane of an image at which a bent lattice measures the
/// distance between two pixel edges and the reach of the plane from the centre of the box.
const LATTICE_PROBES: usize = 17;

/// Builds the lattice of an image in cylindrical or spherical axes, in figure space, with one depth per node.
///
/// Along both directions of the plane the lattice lines are the pixel edges, thinned by [`thin_edges`] so that no
/// lattice cell is shorter than a point at any of [`LATTICE_PROBES`] positions across the plane, so that every pixel
/// boundary is drawn where the axes put it. Along a direction that carries an angle the lines are then refined
/// evenly in angle between the pixel edges, so that the chord of every lattice cell strays from its arc by at most
/// [`super::plane::CHORD_ERROR_PT`] for an arc of the largest radius that the plane reaches from the centre of the box;
/// an orthographic projection never lengthens the sagitta of an arc, so the bound holds on the page in every view.
/// A direction along the radius or the height is a straight line in the box and needs no refinement. Every node is the
/// data point of its pixel-space position on the plane's offset (the lower limit of the third axis when it has none),
/// mapped through the axes with a radius beyond the centre side of its limits held at the lower limit, and carries its projected depth pushed back by `bias`. Returns `None` when a node cannot
/// be placed.
fn curved_image_mesh(
    projector: &Projector,
    image: &ImageData,
    low: [f64; 3],
    bias: f64,
) -> Option<ImageMesh> {
    let [columns, rows] = image.plane_dims();
    let third = image.offset_dim();
    let (x0, x1) = image::edges(image.placement.columns, image.nx);
    let (y0, y1) = image::edges(image.placement.rows, image.ny);
    let offset = image.placement.plane.offset().unwrap_or(low[third]);
    let (nx, ny) = (image.nx as f64, image.ny as f64);
    let data = |u: f64, v: f64| {
        let mut p = [0.0; 3];
        p[columns] = x0 + (x1 - x0) * u / nx;
        p[rows] = y0 + (y1 - y0) * v / ny;
        p[third] = offset;
        p
    };
    // A point of the box scaled to points on the page, before the camera turns it.
    let sides = projector.sides();
    let scaled = |p: [f64; 3]| -> [f64; 3] {
        let n = projector.normalise_held(p);
        std::array::from_fn(|k| n[k] * sides[k] * projector.scale)
    };
    let distance = |a: [f64; 3], b: [f64; 3]| {
        let d = (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt();
        if d.is_finite() { d } else { 0.0 }
    };
    let probes = |n: f64| -> Vec<f64> {
        (0..LATTICE_PROBES)
            .map(|k| n * k as f64 / (LATTICE_PROBES - 1) as f64)
            .collect()
    };
    let (across_rows, across_columns) = (probes(ny), probes(nx));
    let u = thin_edges(image.nx, |a, b| {
        across_rows
            .iter()
            .map(|&v| distance(scaled(data(a as f64, v)), scaled(data(b as f64, v))))
            .fold(0.0, f64::max)
    });
    let v = thin_edges(image.ny, |a, b| {
        across_columns
            .iter()
            .map(|&u| distance(scaled(data(u, a as f64)), scaled(data(u, b as f64))))
            .fold(0.0, f64::max)
    });
    let reach = across_columns
        .iter()
        .flat_map(|&u| across_rows.iter().map(move |&v| (u, v)))
        .map(|(u, v)| distance(scaled(data(u, v)), [0.0; 3]))
        .fold(0.0, f64::max);
    let angular = projector.stage.angular();
    let refine = |edges: Vec<f64>, dim: usize, span: f64, n: f64| {
        if !angular[dim] {
            return edges;
        }
        let per_pixel = (span / n * projector.stage.radians_per_unit(dim)).abs();
        let mut refined = vec![edges[0]];
        for pair in edges.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let pieces = super::plane::arc_pieces(per_pixel * (b - a), reach);
            for j in 1..=pieces {
                refined.push(if j == pieces {
                    b
                } else {
                    a + (b - a) * j as f64 / pieces as f64
                });
            }
        }
        refined
    };
    let u = refine(u, columns, x1 - x0, nx);
    let v = refine(v, rows, y1 - y0, ny);
    let mut points = Vec::with_capacity(u.len() * v.len());
    let mut depths = Vec::with_capacity(u.len() * v.len());
    for vj in &v {
        for ui in &u {
            let (point, depth) = projector.project(projector.normalise_held(data(*ui, *vj)))?;
            points.push(point);
            depths.push(depth - bias);
        }
    }
    Some(ImageMesh {
        u,
        v,
        points,
        depths: Some(depths),
    })
}

/// Builds the lattice of an image whose plane has a logarithmic axis, in figure space, with one depth per node in 3D.
///
/// Along a logarithmic axis the lattice lines are the pixel edges, thinned by [`lattice_edges`]; along a linear one
/// they are the two outer edges. Every node is the data point at its pixel edges, on the plane's offset, mapped
/// through the axes, so each kept pixel edge is placed exactly. In 3D the depth of each node is its projected depth,
/// pushed back by `bias` (see [`place_image`]). Returns `None` when a node cannot be placed.
fn image_mesh(draw: &Draw, image: &ImageData, bias: f64) -> Option<ImageMesh> {
    match draw.space {
        Space::TwoD(plane) if plane.is_polar() => return polar_image_mesh(&plane, image),
        Space::ThreeD(projector) if projector.stage.is_curved() => {
            return curved_image_mesh(projector, image, draw.low, bias);
        }
        _ => {}
    }
    let [columns, rows] = image.plane_dims();
    let third = image.offset_dim();
    let (x0, x1) = image::edges(image.placement.columns, image.nx);
    let (y0, y1) = image::edges(image.placement.rows, image.ny);
    let offset = image.placement.plane.offset().unwrap_or(draw.low[third]);
    let (nx, ny) = (image.nx as f64, image.ny as f64);
    let data = |u: f64, v: f64| {
        let mut p = [0.0; 3];
        p[columns] = x0 + (x1 - x0) * u / nx;
        p[rows] = y0 + (y1 - y0) * v / ny;
        p[third] = offset;
        p
    };
    let log = logarithmic_axes(&draw.space);
    // Distances along one axis are measured with the other at its first edge; the projection of either kind of axes
    // is affine in the normalised coordinates, so they are the same at any other.
    let page = |p: [f64; 3]| {
        draw.space
            .map(p)
            .map_or(Point::new(f64::NAN, f64::NAN), |m| m.0)
    };
    let u = lattice_edges(image.nx, log[columns], |k| page(data(k as f64, 0.0)));
    let v = lattice_edges(image.ny, log[rows], |k| page(data(0.0, k as f64)));
    let mut points = Vec::with_capacity(u.len() * v.len());
    let mut depths = Vec::with_capacity(u.len() * v.len());
    for vj in &v {
        for ui in &u {
            let (point, depth) = draw.space.map(data(*ui, *vj))?;
            points.push(point);
            depths.push(depth - bias);
        }
    }
    Some(ImageMesh {
        u,
        v,
        points,
        depths: draw.space.is_3d().then_some(depths),
    })
}

/// Builds the lattice of an image in polar axes, in figure space.
///
/// The angle depends on x alone and the radius on y alone, so the axis coordinates of every pixel edge are found along
/// each axis separately. Along the radius the lattice lines are the pixel edges, thinned by [`lattice_edges`] so that
/// no lattice cell is shorter than a point. Along the angle they are the pixel edges thinned likewise by their arc
/// length at the outermost radius of the image, and then refined with lines between the pixel edges, evenly in angle,
/// so that the chord of every lattice cell strays from its arc by at most [`super::plane::CHORD_ERROR_PT`] at that
/// radius. A node below the radial lower limit lies at the edge of the hole or the centre rather than being reflected
/// through it. Returns `None` when a pixel edge cannot be placed.
fn polar_image_mesh(plane: &Plane, image: &ImageData) -> Option<ImageMesh> {
    let [columns, rows] = image.plane_dims();
    let (x0, x1) = image::edges(image.placement.columns, image.nx);
    let (y0, y1) = image::edges(image.placement.rows, image.ny);
    let (nx, ny) = (image.nx as f64, image.ny as f64);
    // The data value of each lattice direction at a pixel-space coordinate, and the axis coordinate it maps to.
    let value = |dim: usize, t: f64| {
        if dim == columns {
            x0 + (x1 - x0) * t / nx
        } else {
            y0 + (y1 - y0) * t / ny
        }
    };
    let inner = plane.y.start.min(plane.y.end);
    let coord = |dim: usize, t: f64| {
        let v = value(dim, t);
        let c = if dim == 0 {
            plane.x.to_figure(v)
        } else {
            plane.y.to_figure(v).max(inner)
        };
        c.is_finite().then_some(c)
    };
    let edges_of = |dim: usize, n: usize| -> Option<Vec<f64>> {
        (0..=n).map(|k| coord(dim, k as f64)).collect()
    };
    let column_coords = edges_of(columns, image.nx)?;
    let row_coords = edges_of(rows, image.ny)?;
    let radii = if columns == 0 {
        &row_coords
    } else {
        &column_coords
    };
    let outer = radii.iter().copied().fold(0.0, f64::max);
    let lattice = |dim: usize, n: usize, coords: &[f64]| {
        let scale = if dim == 0 { outer } else { 1.0 };
        let kept = lattice_edges(n, true, |k| Point::new(scale * coords[k], 0.0));
        if dim != 0 {
            return kept;
        }
        let mut refined = vec![kept[0]];
        for pair in kept.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let swept = coords[b as usize] - coords[a as usize];
            let pieces = super::plane::arc_pieces(swept, outer);
            for j in 1..=pieces {
                refined.push(if j == pieces {
                    b
                } else {
                    a + (b - a) * j as f64 / pieces as f64
                });
            }
        }
        refined
    };
    let u = lattice(columns, image.nx, &column_coords);
    let v = lattice(rows, image.ny, &row_coords);
    let mut points = Vec::with_capacity(u.len() * v.len());
    for vj in &v {
        for ui in &u {
            let (cu, cv) = (coord(columns, *ui)?, coord(rows, *vj)?);
            let (phi, rho) = if columns == 0 { (cu, cv) } else { (cv, cu) };
            points.push(plane.place(Point::new(phi, rho)));
        }
    }
    Some(ImageMesh {
        u,
        v,
        points,
        depths: None,
    })
}

/// Draws an image of any kind as one image item, pushed as one primitive at the key [`place_image`] gives, and
/// records its placement in the hit map when the axes is two-dimensional.
///
/// When the axes of the plane of the image are linear, the image is drawn in pixel space beneath one group whose
/// transform places it in the axes, carrying the plane of its depth in 3D. When an axis of its plane is logarithmic,
/// it is drawn through the mesh of [`image_mesh`] in figure space, carrying a depth per node in 3D, and counts its
/// pixels as dense content, because a backend that cannot draw a warped raster (the PDF exporter) writes it as one
/// path per pixel. An image drawn over a rectangle is never wrapped in a dense group, since it is already a raster.
///
/// The samples run in row order from row 0 and are never reordered: a range that runs backwards mirrors the image
/// through its placement alone, so the row and column that a hit resolves to index the artist's array. A scalar
/// image is coloured through `scale`, its colour scale. An image whose corners or lattice nodes cannot be placed is
/// skipped with a warning naming it.
fn draw_image(draw: &mut Draw, id: NodeId, image: &ImageData, scale: Option<&ResolvedScale>) {
    let skip = |draw: &mut Draw| {
        draw.ctx.warn(
            Some(id),
            "The artist is not drawn because the corners of the image cannot be placed in the axes.",
        );
    };
    // A polar plane cannot be placed affinely, so only its mesh is placed, and it is sorted as a 2D artist. A plane
    // bent by cylindrical or spherical axes is sorted at the mean depth of its lattice less the face bias, since it
    // never lies flat on a face of the box.
    let placed = match draw.space {
        Space::TwoD(plane) if plane.is_polar() => Some((Transform::IDENTITY, 0.0, None)),
        Space::ThreeD(projector) if projector.stage.is_curved() => {
            Some((Transform::IDENTITY, 0.0, None))
        }
        _ => place_image(draw, image),
    };
    let curved = matches!(draw.space, Space::ThreeD(projector) if projector.stage.is_curved());
    let Some((transform, key, plane)) = placed else {
        return skip(draw);
    };
    let (nx, ny) = (image.nx, image.ny);
    if plane_is_warped(&draw.space, image) {
        // An image inside the box is sorted, and its depths pushed back, by the face bias; one on a face is not.
        let bias = if draw.space.is_3d() && key.is_finite() {
            FACE_DEPTH_BIAS
        } else {
            0.0
        };
        let Some(mesh) = image_mesh(draw, image, bias) else {
            return skip(draw);
        };
        // The depths of a bent lattice are already pushed back by the bias, so their mean is the key.
        let key = match mesh.depths.as_deref() {
            Some(depths) if curved && !depths.is_empty() => {
                depths.iter().sum::<f64>() / depths.len() as f64
            }
            _ => key,
        };
        let raster = image::resolve(image, scale);
        draw.out.push((
            key,
            Item {
                source: Some(id),
                kind: ItemKind::Image(ImageItem {
                    geometry: ImageGeometry::Mesh(mesh),
                    width: nx as u32,
                    height: ny as u32,
                    channels: raster.channels,
                    samples: raster.samples,
                    depth: None,
                }),
            },
        ));
        *draw.dense.entry(id).or_default() += (nx as u64) * (ny as u64);
        if let Space::TwoD(Plane { x, y, warp }) = draw.space {
            let columns = <[f64; 2]>::from(image::edges(image.placement.columns, nx));
            let rows = <[f64; 2]>::from(image::edges(image.placement.rows, ny));
            let to_pixel = match warp {
                Warp::None => PixelMap::Axes {
                    x,
                    y,
                    columns,
                    rows,
                    pixels: [nx, ny],
                },
                Warp::Polar { centre } => PixelMap::Polar {
                    centre,
                    x,
                    y,
                    columns,
                    rows,
                    pixels: [nx, ny],
                },
            };
            draw.images.push(ImageHit {
                axes: draw.axes,
                artist: id,
                to_pixel,
                columns: nx,
                rows: ny,
            });
        }
        return;
    }
    let raster = image::resolve(image, scale);
    let item = Item {
        source: Some(id),
        kind: ItemKind::Image(ImageItem {
            geometry: ImageGeometry::Rect(Rect::new(0.0, 0.0, nx as f64, ny as f64)),
            // The data stage refuses an image with more pixels along an axis than fit in 32 bits.
            width: nx as u32,
            height: ny as u32,
            channels: raster.channels,
            samples: raster.samples,
            depth: plane,
        }),
    };
    draw.out.push((
        key,
        Item {
            source: Some(id),
            kind: ItemKind::Group {
                clip: None,
                transform: Some(transform),
                items: vec![item],
            },
        },
    ));
    if !draw.space.is_3d()
        && let Some(to_pixel) = transform.inverse()
    {
        draw.images.push(ImageHit {
            axes: draw.axes,
            artist: id,
            to_pixel: PixelMap::Affine(to_pixel),
            columns: nx,
            rows: ny,
        });
    }
}
