//! Alpha, opacity and visibility: the transparency that artists carry into the display list, and the parts of an
//! artist that are left out of it.
//!
//! An alpha array gives every node of a surface, or every pixel of a colour-indexed or colour-mapped image, its own
//! transparency, while an opacity is one number for the whole artist (or, for a surface, one for its faces and one
//! for their edges, and for a contour, one for its filled bands and one for its isolines). What reaches the display list is the product of the colour's own alpha, the alpha array and the
//! opacity, baked into the fill and stroke colours of a surface and into the samples of an image, so that every
//! backend draws it without knowing where it came from.
//!
//! Every line and every fill of an artist holds an opacity and a visibility of its own. A hidden part is not drawn
//! and leaves the other parts of the artist exactly as they are.

use ironlab_ir::{
    Artist, Colour, ColourSpec, Frame, InsideLegend, Label, Legend, LegendLocation, Levels, Limits,
    MarkerShape, NodeId, OutOfRange, View3d,
};
use ironlab_scene::Scene;
use ironlab_scene::display::ImageItem;
use ironlab_scene::hit::LegendOwner;

use crate::common::{Fx, compile_figure, out_of_range, rgb8, text, xy};
use crate::probe::{Leaf, entry_artist, from_source, inside, leaves, marker_instances, pixel};

/// Columns and rows of the fixture surface: two faces side by side.
const X: [f64; 3] = [0.0, 1.0, 2.0];
const Y: [f64; 2] = [0.0, 1.0];

/// The face alpha of the fixture surface at its nodes, in row order. The left face has corners 0.2, 0.4, 0.8 and
/// 0.6, whose mean is 0.5; the right face has a NaN corner, so it is transparent.
const FACE_ALPHA: [f64; 6] = [0.2, 0.4, f64::NAN, 0.6, 0.8, 1.0];
/// The edge alpha of the fixture surface at its nodes, in row order. Clamped to `[0, 1]`, the left face has corners
/// 1, 1, 0 and 0, whose mean is 0.5, and the right face has corners 1, 1, 1 and 0, whose mean is 0.75: the values
/// are clamped before they are averaged, so the 2 and the −1 count as 1 and 0.
const EDGE_ALPHA: [f64; 6] = [2.0, 1.0, 1.0, -1.0, 0.0, 1.0];

const RED: Colour = Colour {
    r: 1.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

/// A surface over the fixture grid, red faces with black edges, given the fixture alpha arrays and the opacities
/// `face` and `edge`, in a 2D or a 3D axes.
fn alpha_surface(three_d: bool, face: f64, edge: f64) -> (Scene, NodeId) {
    let mut fx = Fx::new();
    let ax = if three_d {
        fx.axes3d(0, 0, View3d::default())
    } else {
        fx.axes2d(0, 0)
    };
    let face_alpha = fx.matrix(2, 3, FACE_ALPHA.to_vec());
    let edge_alpha = fx.matrix(2, 3, EDGE_ALPHA.to_vec());
    let surface = fx.surface(
        ax,
        &X,
        &Y,
        |x, y| x + y,
        |s| {
            s.face.colour = ColourSpec::Rgba { colour: RED };
            s.face_alpha = Some(face_alpha);
            s.edge_alpha = Some(edge_alpha);
            s.face.opacity = face;
            s.edge.opacity = edge;
        },
    );
    (compile_figure(&fx.build()), surface)
}

#[track_caller]
fn assert_alpha(actual: f32, expected: f64, what: &str) {
    assert!(
        (f64::from(actual) - expected).abs() < 1e-6,
        "{what}: alpha {actual}, expected {expected}"
    );
}

/// Returns the alpha of every fill and every stroke of the leaves of `id`, each list sorted.
fn alphas(scene: &Scene, id: NodeId) -> (Vec<f32>, Vec<f32>) {
    let drawn = from_source(&leaves(scene), id);
    let mut fills: Vec<f32> = drawn
        .iter()
        .filter_map(Leaf::path)
        .filter_map(|p| p.fill.as_ref().map(|f| f.colour.a))
        .collect();
    let mut strokes: Vec<f32> = drawn
        .iter()
        .filter_map(Leaf::path)
        .filter_map(|p| p.stroke.as_ref().map(|s| s.colour.a))
        .collect();
    fills.sort_by(f32::total_cmp);
    strokes.sort_by(f32::total_cmp);
    (fills, strokes)
}

// Why: the issue asks for the faces and the edges of a surface to be controlled independently, and for the rendered
// transparency to be the alpha times the opacity. In a 2D axes a face is one path carrying its fill and its edge, so
// the fill must take the face alpha (the mean of its corners) times the face opacity and the edge the edge alpha
// times the edge opacity, a face with a NaN corner of face alpha must lose its fill but keep its edge, and alpha
// outside [0, 1] must be clamped before it is averaged.
#[test]
fn a_2d_surface_takes_face_and_edge_alpha_times_their_opacities_independently() {
    let (scene, surface) = alpha_surface(false, 0.5, 0.8);
    let drawn = from_source(&leaves(&scene), surface);
    assert_eq!(drawn.len(), 2, "both faces are drawn: {drawn:?}");
    let (fills, strokes) = alphas(&scene, surface);
    assert_eq!(fills.len(), 1, "the face with a NaN corner has no fill");
    assert_alpha(fills[0], 0.5 * 0.5, "the left face fill");
    let fill = drawn
        .iter()
        .filter_map(Leaf::path)
        .find_map(|p| p.fill.as_ref())
        .unwrap();
    assert_eq!(
        rgb8(fill.colour),
        [255, 0, 0],
        "the colour itself is unchanged"
    );
    assert_eq!(strokes.len(), 2, "both faces keep their edges");
    assert_alpha(strokes[0], 0.5 * 0.8, "the left face edge");
    assert_alpha(strokes[1], 0.75 * 0.8, "the right face edge");
}

// Why: in a 3D axes the fill of a face and its edge are separate items, the edge being a ring filled with the edge
// colour so that it never spills over its neighbours; the ring must therefore carry the edge transparency in its
// fill, and the face its own, or a translucent surface would show opaque edges (or opaque faces) in 3D alone.
#[test]
fn a_3d_surface_carries_face_and_edge_transparency_into_its_faces_and_edge_rings() {
    let (scene, surface) = alpha_surface(true, 0.5, 0.8);
    let drawn = from_source(&leaves(&scene), surface);
    let rings: Vec<f32> = drawn
        .iter()
        .filter(|l| l.subpaths().len() == 2)
        .filter_map(|l| l.path().and_then(|p| p.fill.as_ref()).map(|f| f.colour.a))
        .collect();
    let faces: Vec<f32> = drawn
        .iter()
        .filter(|l| l.subpaths().len() == 1)
        .filter_map(|l| l.path().and_then(|p| p.fill.as_ref()).map(|f| f.colour.a))
        .collect();
    assert_eq!(
        faces.len(),
        1,
        "the face with a NaN corner has no fill: {drawn:?}"
    );
    assert_alpha(faces[0], 0.5 * 0.5, "the left face fill");
    let mut rings = rings;
    rings.sort_by(f32::total_cmp);
    assert_eq!(
        rings.len(),
        2,
        "both faces keep their edge rings: {drawn:?}"
    );
    assert_alpha(rings[0], 0.5 * 0.8, "the left face edge ring");
    assert_alpha(rings[1], 0.75 * 0.8, "the right face edge ring");
}

// Why: an opacity of 0 is the cheap way to hide the faces or the edges of a surface (a wireframe from a surface, or
// faces without a mesh), so the part made fully transparent must not be emitted at all, rather than drawn invisibly
// at the cost of the geometry, while the other part is drawn as usual; with both at 0 nothing is drawn.
#[test]
fn an_opacity_of_zero_omits_the_faces_or_the_edges() {
    for three_d in [false, true] {
        let (scene, surface) = alpha_surface(three_d, 0.0, 1.0);
        let (fills, strokes) = alphas(&scene, surface);
        assert!(fills.iter().all(|&a| a != 0.0), "3D {three_d}: {fills:?}");
        let rings = from_source(&leaves(&scene), surface)
            .iter()
            .filter(|l| l.subpaths().len() == 2)
            .count();
        assert_eq!(
            strokes.len() + rings,
            2,
            "3D {three_d}: the edges of both faces are drawn"
        );
        if !three_d {
            assert!(fills.is_empty(), "no face is filled: {fills:?}");
        } else {
            assert_eq!(fills.len(), rings, "only the rings are filled");
        }

        let (scene, surface) = alpha_surface(three_d, 0.0, 0.0);
        assert!(
            from_source(&leaves(&scene), surface).is_empty(),
            "3D {three_d}: a surface with neither faces nor edges draws nothing"
        );
        assert!(scene.warnings.is_empty(), "{:?}", scene.warnings);
    }
}

// Why: every figure made before alpha and opacity existed is opaque, and must be drawn exactly as before; a surface
// whose alpha is 1 everywhere and whose opacities are 1 is the same opaque surface, so it must compile to the same
// display list, bit for bit, which a multiplication that is not exact at 1 would break.
#[test]
fn alpha_of_one_and_opacity_of_one_leave_a_surface_exactly_as_it_was() {
    for three_d in [false, true] {
        let build = |with_alpha: bool| {
            let mut fx = Fx::new();
            let ax = if three_d {
                fx.axes3d(0, 0, View3d::default())
            } else {
                fx.axes2d(0, 0)
            };
            let ones = fx.matrix(2, 3, vec![1.0; 6]);
            fx.surface(
                ax,
                &X,
                &Y,
                |x, y| x * y,
                |s| {
                    s.edge.colour = ColourSpec::Rgba {
                        colour: Colour::rgba(0.0, 0.0, 0.0, 0.3),
                    };
                    if with_alpha {
                        s.face_alpha = Some(ones);
                        s.edge_alpha = Some(ones);
                    }
                },
            );
            compile_figure(&fx.build()).display_list
        };
        assert_eq!(build(true), build(false), "3D {three_d}");
    }
}

/// The colour of the isolines of the fixture contour: blue, itself half transparent.
const HALF_BLUE: Colour = Colour {
    r: 0.0,
    g: 0.0,
    b: 1.0,
    a: 0.5,
};

/// A 2D contour of `x + y` over the fixture grid, at levels 1 and 2, filled or not, with isolines of the colour
/// `line` and the opacities `line_opacity` and `fill_opacity`.
fn opacity_contour(
    fill: bool,
    line: ColourSpec,
    line_opacity: f64,
    fill_opacity: f64,
) -> (Scene, NodeId) {
    let mut fx = Fx::new();
    let ax = fx.axes2d(0, 0);
    let contour = fx.contour(
        ax,
        &X,
        &Y,
        |x, y| x + y,
        |c| {
            c.levels = Some(Levels::Explicit {
                values: vec![1.0, 2.0],
            });
            c.fill.visible = fill;
            c.line.colour = line;
            c.line.opacity = line_opacity;
            c.fill.opacity = fill_opacity;
        },
    );
    (compile_figure(&fx.build()), contour)
}

// Why: a filled contour is often laid over an image or a surface, so its bands must be fadeable without fading the
// isolines that mark the levels, and the reverse: the band fills must take the colourmap colour's alpha times the
// fill opacity alone, and the isolines their own colour's alpha times the line opacity alone. Isolines that take
// the colourmap (those of an unfilled contour) must be faded by the line opacity too.
#[test]
fn a_contour_fades_its_bands_and_its_isolines_by_their_own_opacities() {
    let (scene, contour) = opacity_contour(true, ColourSpec::Rgba { colour: HALF_BLUE }, 0.8, 0.4);
    let (fills, strokes) = alphas(&scene, contour);
    assert!(!fills.is_empty(), "the bands are drawn");
    for &a in &fills {
        assert_alpha(a, 0.4, "a band fill");
    }
    assert_eq!(strokes.len(), 2, "both isolines are drawn: {strokes:?}");
    for &a in &strokes {
        assert_alpha(a, 0.5 * 0.8, "an isoline");
    }

    let (scene, contour) = opacity_contour(false, ColourSpec::Colourmapped, 0.25, 0.4);
    let (fills, strokes) = alphas(&scene, contour);
    assert!(fills.is_empty(), "an unfilled contour has no bands");
    assert_eq!(strokes.len(), 2, "both isolines are drawn: {strokes:?}");
    for &a in &strokes {
        assert_alpha(a, 0.25, "a colourmapped isoline");
    }
}

// Why: an opacity of 0 is the cheap way to show only the bands or only the isolines of a filled contour, so the part
// made fully transparent must not be emitted at all, rather than drawn invisibly at the cost of the geometry, while
// the other part is drawn as usual; with both at 0 nothing is drawn, and nothing is warned about.
#[test]
fn an_opacity_of_zero_omits_the_bands_or_the_isolines() {
    let line = ColourSpec::Rgba { colour: HALF_BLUE };
    let (scene, contour) = opacity_contour(true, line, 1.0, 0.0);
    let (fills, strokes) = alphas(&scene, contour);
    assert!(fills.is_empty(), "no band is drawn: {fills:?}");
    assert_eq!(strokes.len(), 2, "both isolines are drawn: {strokes:?}");

    let (scene, contour) = opacity_contour(true, line, 0.0, 1.0);
    let (fills, strokes) = alphas(&scene, contour);
    assert!(!fills.is_empty(), "the bands are drawn");
    assert!(strokes.is_empty(), "no isoline is drawn: {strokes:?}");

    let (scene, contour) = opacity_contour(true, line, 0.0, 0.0);
    assert!(
        from_source(&leaves(&scene), contour).is_empty(),
        "a contour with neither bands nor isolines draws nothing"
    );
    assert!(scene.warnings.is_empty(), "{:?}", scene.warnings);
}

// Why: every contour made before its opacities existed has opacities of 1, and must be drawn exactly as before: the
// bands exactly opaque and the isolines exactly their own colour's alpha. A multiplication that is not exact at 1
// would make every such contour faintly translucent, which a backend would then blend (or, in a PDF, rasterise)
// for nothing.
#[test]
fn opacities_of_one_leave_the_colours_of_a_contour_exactly_as_given() {
    let (scene, contour) = opacity_contour(true, ColourSpec::Rgba { colour: HALF_BLUE }, 1.0, 1.0);
    let (fills, strokes) = alphas(&scene, contour);
    assert!(!fills.is_empty(), "the bands are drawn");
    assert!(fills.iter().all(|&a| a == 1.0), "bands: {fills:?}");
    assert_eq!(
        strokes,
        [0.5, 0.5],
        "the isolines keep the alpha of their colour"
    );
}

/// Compiles a figure holding one 2D axes, prepared by `add`, and returns the image item of the artist it adds.
fn compiled_image(add: impl FnOnce(&mut Fx, NodeId) -> NodeId) -> ImageItem {
    let mut fx = Fx::new();
    let ax = fx.axes2d(0, 0);
    let id = add(&mut fx, ax);
    let scene = compile_figure(&fx.build());
    assert!(scene.warnings.is_empty(), "{:?}", scene.warnings);
    let drawn = from_source(&leaves(&scene), id);
    assert_eq!(drawn.len(), 1, "an image is one leaf");
    drawn[0].image().expect("an image item").clone()
}

// Why: alpha data is how a measurement says where it can be trusted (a PIV confidence, a mask), so each pixel's
// alpha must multiply its colour's alpha and the opacity: a NaN alpha (no confidence at all) is transparent, an
// alpha outside [0, 1] is clamped, and the colour of a translucent pixel is left as the colourmap gives it.
#[test]
fn a_mapped_image_multiplies_each_pixel_by_its_alpha_and_by_the_opacity() {
    let item = compiled_image(|fx, ax| {
        let alpha = fx.matrix(1, 4, vec![0.5, f64::NAN, 2.0, -1.0]);
        let id = fx.imagesc(
            ax,
            vec![1, 4],
            vec![1.0, 2.0, 3.0, 4.0],
            xy(None, None),
            |m| {
                m.alpha = Some(alpha);
                m.opacity = 0.5;
            },
        );
        fx.axes_scale_mut(ax).limits = Limits::Manual {
            min: 0.0,
            max: 10.0,
        };
        id
    });
    assert_eq!(item.channels, ImageItem::RGBA);
    assert_eq!(pixel(&item, 0, 0)[3], 64, "0.5 × 0.5 = 0.25, quantised");
    assert_eq!(
        pixel(&item, 0, 1),
        [0, 0, 0, 0],
        "a NaN alpha is transparent"
    );
    assert_eq!(pixel(&item, 0, 2)[3], 128, "an alpha of 2 counts as 1");
    assert_eq!(
        pixel(&item, 0, 3),
        [0, 0, 0, 0],
        "an alpha of −1 counts as 0"
    );
}

// Why: an image's arrays may hold bytes from 0 to 255, and its alpha may too, as a camera mask or an 8-bit alpha
// channel is delivered; a byte alpha must be read as a fraction of 255, not as a number to clamp to 1.
#[test]
fn an_indexed_image_reads_an_alpha_of_bytes_as_fractions_of_255() {
    let item = compiled_image(|fx, ax| {
        let alpha = fx.bytes(vec![1, 3], vec![51, 0, 255]);
        fx.indexed_image(ax, vec![1, 3], vec![0u8, 10, 255], xy(None, None), |i| {
            i.alpha = Some(alpha)
        })
    });
    assert_eq!(item.channels, ImageItem::RGBA);
    assert_eq!(pixel(&item, 0, 0)[3], 51);
    assert_eq!(pixel(&item, 0, 1)[3], 0);
    assert_eq!(pixel(&item, 0, 2)[3], 255);
}

// Why: the issue defines the transparency of an RGBA image as its alpha channel times the opacity, and an RGB image
// with an opacity below 1 as uniformly translucent: so an RGB image must gain an alpha channel when, and only when,
// its opacity is below 1, and an RGBA image's own alpha must be multiplied rather than replaced.
#[test]
fn a_true_colour_image_multiplies_its_alpha_channel_by_the_opacity() {
    let rgba = compiled_image(|fx, ax| {
        fx.image(
            ax,
            vec![1, 2, 4],
            vec![1.0, 0.0, 0.0, 0.5, 0.0, 1.0, 0.0, 1.0],
            xy(None, None),
            |i| i.opacity = 0.5,
        )
    });
    assert_eq!(pixel(&rgba, 0, 0), [255, 0, 0, 64], "0.5 × 0.5 = 0.25");
    assert_eq!(pixel(&rgba, 0, 1), [0, 255, 0, 128], "1 × 0.5");

    let rgb = compiled_image(|fx, ax| {
        fx.image(ax, vec![1, 1, 3], vec![10u8, 20, 30], xy(None, None), |i| {
            i.opacity = 0.5
        })
    });
    assert_eq!(
        rgb.channels,
        ImageItem::RGBA,
        "a translucent RGB image gains alpha"
    );
    assert_eq!(pixel(&rgb, 0, 0), [10, 20, 30, 128]);

    let opaque = compiled_image(|fx, ax| {
        fx.image(
            ax,
            vec![1, 1, 3],
            vec![10u8, 20, 30],
            xy(None, None),
            |_| {},
        )
    });
    assert_eq!(
        opaque.channels,
        ImageItem::RGB,
        "an opaque RGB image stays RGB"
    );
}

// Why: an out-of-range policy colour stands in for the colour of a pixel, so it is that pixel's colour as far as
// transparency goes: the pixel's alpha and the image's opacity must multiply the policy colour's own alpha, or a
// masked or faded image would show its out-of-range pixels at full strength.
#[test]
fn an_out_of_range_policy_colour_is_multiplied_by_the_pixel_alpha_and_the_opacity() {
    let item = compiled_image(|fx, ax| {
        let alpha = fx.matrix(1, 2, vec![0.5, 1.0]);
        let id = fx.imagesc(ax, vec![1, 2], vec![-5.0, 5.0], xy(None, None), |m| {
            m.alpha = Some(alpha);
            m.opacity = 0.5;
        });
        let scale = fx.axes_scale_mut(ax);
        scale.limits = Limits::Manual {
            min: 0.0,
            max: 10.0,
        };
        scale.below = out_of_range(OutOfRange::Rgba {
            colour: Colour::rgba(0.0, 0.0, 1.0, 0.8),
        });
        id
    });
    assert_eq!(pixel(&item, 0, 0), [0, 0, 255, 51], "0.8 × 0.5 × 0.5 = 0.2");
    assert_eq!(pixel(&item, 0, 1)[3], 128, "1 × 1 × 0.5");
}

// Why: an image without alpha data and with an opacity of 1 is every image made before alpha and opacity existed,
// and a backend uploads a three-channel image without blending; an alpha of 255 everywhere and an opacity of 1 must
// leave the samples and their channel count exactly as they were.
#[test]
fn alpha_of_one_and_opacity_of_one_leave_an_image_exactly_as_it_was() {
    let build = |with_alpha: bool| {
        compiled_image(|fx, ax| {
            let alpha = fx.bytes(vec![2, 2], vec![255; 4]);
            fx.imagesc(
                ax,
                vec![2, 2],
                vec![1.0, 2.0, 3.0, 4.0],
                xy(None, None),
                |m| {
                    if with_alpha {
                        m.alpha = Some(alpha);
                    }
                },
            )
        })
    };
    let (with, without) = (build(true), build(false));
    assert_eq!(with.channels, ImageItem::RGB);
    assert_eq!(with, without);
}

/// The alpha of every fill and every stroke of the leaves of axes `ax` drawn inside a legend entry, as
/// `(fills, strokes)`. The pixels of an image count as fills, so that the test holds whether a sample is drawn as
/// paths or as an image (a sweep of a scale may be either); an 8-bit pixel's alpha is exact to half a step.
fn sample_alphas(scene: &Scene, ax: NodeId, artist: NodeId) -> (Vec<f32>, Vec<f32>) {
    let entry = scene
        .hit_map
        .legend_entries
        .iter()
        .find(|e| e.legend == LegendOwner::Axes(ax) && entry_artist(e) == artist)
        .expect("the artist has a legend entry");
    let drawn: Vec<Leaf> = leaves(scene)
        .into_iter()
        .filter(|l| l.source == Some(ax) && l.bbox().is_some_and(|b| inside(b, entry.rect, 0.5)))
        .collect();
    let mut fills: Vec<f32> = drawn
        .iter()
        .filter_map(Leaf::path)
        .filter_map(|p| p.fill.as_ref().map(|f| f.colour.a))
        .collect();
    for image in drawn.iter().filter_map(Leaf::image) {
        for row in 0..image.height as usize {
            for column in 0..image.width as usize {
                fills.push(f32::from(pixel(image, row, column)[3]) / 255.0);
            }
        }
    }
    let strokes = drawn
        .iter()
        .filter_map(Leaf::path)
        .filter_map(|p| p.stroke.as_ref().map(|s| s.colour.a))
        .collect();
    (fills, strokes)
}

/// Asserts that a sample draws some of the given paint, and that every piece of it has the expected alpha.
#[track_caller]
fn assert_all_alpha(actual: &[f32], expected: f64, what: &str) {
    assert!(!actual.is_empty(), "{what} is drawn");
    for a in actual {
        assert!(
            (f64::from(*a) - expected).abs() <= 0.5 / 255.0 + 1e-6,
            "{what}: alpha {a}, expected {expected}: {actual:?}"
        );
    }
}

// Why: the legend key of an artist should look like the artist, so a translucent surface or image is keyed by a
// translucent sample; the alpha arrays vary over the artist and have no single value to show, so only the opacity
// carries into the key. The sample of a colour-mapped image is a sweep of its scale, drawn as paths or as an image,
// and every part of it takes the opacity.
#[test]
fn the_legend_sample_of_a_surface_or_image_takes_its_opacity() {
    let mut fx = Fx::new();
    let ax = fx.axes2d(0, 0);
    let surface = fx.surface(
        ax,
        &X,
        &Y,
        |x, y| x + y,
        |s| {
            s.label = text("surface").map(Label::new);
            s.face.colour = ColourSpec::Rgba { colour: RED };
            s.face.opacity = 0.4;
        },
    );
    let image = fx.imagesc(ax, vec![1, 2], vec![1.0, 2.0], xy(None, None), |m| {
        m.label = text("image").map(Label::new);
        m.opacity = 0.25;
    });
    fx.ax(ax).legend = Some(Legend::Inside(InsideLegend {
        location: LegendLocation::NorthEast,
        frame: Frame { visible: true },
        ..InsideLegend::default()
    }));
    let scene = compile_figure(&fx.build());
    for (artist, expected) in [(surface, 0.4), (image, 0.25)] {
        let (fills, _) = sample_alphas(&scene, ax, artist);
        assert_all_alpha(&fills, expected, "the fill of the legend sample");
    }
}

// Why: the legend key of a contour should look like the contour, so a contour whose bands or isolines are faded is
// keyed by a sample faded the same way: the sample of a filled contour (a sweep of its scale) takes the fill opacity
// in its fill and the line opacity in its edge, each independently, and the line of an unfilled contour takes the
// line opacity.
#[test]
fn the_legend_sample_of_a_contour_takes_its_opacities() {
    let mut fx = Fx::new();
    let ax = fx.axes2d(0, 0);
    let filled = fx.contour(
        ax,
        &X,
        &Y,
        |x, y| x + y,
        |c| {
            c.label = text("filled").map(Label::new);
            c.fill.visible = true;
            c.line.colour = ColourSpec::Rgba { colour: HALF_BLUE };
            c.line.opacity = 0.8;
            c.fill.opacity = 0.4;
        },
    );
    let lines = fx.contour(
        ax,
        &X,
        &Y,
        |x, y| x + y,
        |c| {
            c.label = text("lines").map(Label::new);
            c.fill.visible = false;
            c.line.opacity = 0.25;
            c.fill.opacity = 0.4;
        },
    );
    fx.ax(ax).legend = Some(Legend::Inside(InsideLegend {
        location: LegendLocation::NorthEast,
        frame: Frame { visible: true },
        ..InsideLegend::default()
    }));
    let scene = compile_figure(&fx.build());
    let (fills, edges) = sample_alphas(&scene, ax, filled);
    assert_all_alpha(&fills, 0.4, "the fill of the filled contour's sample");
    assert_all_alpha(&edges, 0.5 * 0.8, "the edge of the filled contour's sample");
    let (fills, strokes) = sample_alphas(&scene, ax, lines);
    assert_eq!(
        fills,
        Vec::<f32>::new(),
        "the line sample of an unfilled contour has no fill"
    );
    assert_all_alpha(&strokes, 0.25, "the line sample");
}

// Why: compilation never fails, but a figure can reach it without validation (built by hand, or mid-edit); an alpha
// array that does not have a value for every node or pixel cannot be paired with them, so the artist is left out
// with a warning naming it, as for any other array of the wrong shape, rather than read out of bounds.
#[test]
fn an_alpha_array_of_the_wrong_shape_leaves_the_artist_out_with_a_warning() {
    let mut fx = Fx::new();
    let ax = fx.axes2d(0, 0);
    let short = fx.vector(&[1.0, 1.0]);
    let surface = fx.surface(ax, &X, &Y, |x, y| x + y, |s| s.edge_alpha = Some(short));
    let image = fx.imagesc(ax, vec![2, 2], vec![1.0; 4], xy(None, None), |m| {
        m.alpha = Some(short)
    });
    let scene = compile_figure(&fx.build());
    let leaves = leaves(&scene);
    for id in [surface, image] {
        assert!(from_source(&leaves, id).is_empty(), "{id} is not drawn");
        let warnings: Vec<_> = scene
            .warnings
            .iter()
            .filter(|w| w.node == Some(id))
            .collect();
        assert_eq!(warnings.len(), 1, "{:?}", scene.warnings);
        assert!(warnings[0].message.contains("alpha"), "{:?}", warnings[0]);
    }
}

// ---------------------------------------------------------------------------------
// The opacity of the line of a series and of a quiver
// ---------------------------------------------------------------------------------

/// Sets the line of the quiver that was added last to an axes.
fn quiver_line(fx: &mut Fx, ax: NodeId, edit: impl FnOnce(&mut ironlab_ir::LineStyle)) {
    match fx.ax(ax).artists.last_mut() {
        Some(Artist::Quiver(q)) => edit(&mut q.line),
        other => panic!("expected a quiver, found {other:?}"),
    }
}

// Why: a line laid over other data is faded so that what lies beneath stays readable, so the opacity of the line of
// a series must multiply the alpha of its colour, whether the line has one colour or takes a colour per segment from
// its data. The markers and the fill are parts of their own: markers whose edge follows the colour of the line keep
// the alpha of that colour, and the fill keeps its own opacity, so that a faint line can join bold markers.
#[test]
fn a_series_fades_its_line_by_the_opacity_of_the_line_and_nothing_else() {
    let mut fx = Fx::new();
    let ax = fx.axes2d(0, 0);
    let plain = fx.line(ax, &[0.0, 1.0, 2.0], &[0.0, 1.0, 0.0], None, |s| {
        s.line.colour = ColourSpec::Rgba { colour: HALF_BLUE };
        s.line.opacity = 0.5;
        s.marker = ironlab_ir::MarkerStyle {
            visible: true,
            shape: MarkerShape::Circle,
            ..s.marker
        };
        s.marker.face = ironlab_ir::FillStyle {
            visible: true,
            colour: ColourSpec::Rgba { colour: RED },
            ..s.marker.face
        };
        s.base = Some(0.0);
        s.fill.visible = true;
        s.fill.colour = ColourSpec::Rgba { colour: RED };
        s.fill.opacity = 0.8;
    });
    let scale = fx.axes_scale(ax);
    let segments = fx.series(ax, &[0.0, 1.0, 2.0], &[1.0, 2.0, 1.0], None, |s, fx| {
        s.colour = Some(fx.vector(&[0.0, 1.0]));
        s.colour_scale = Some(scale);
        s.line.colour = ColourSpec::Colourmapped;
        s.line.opacity = 0.25;
    });
    let figure = fx.build();
    assert_eq!(figure.validate().errors, vec![]);
    let scene = compile_figure(&figure);

    let (fills, strokes) = alphas(&scene, plain);
    assert_all_alpha(&strokes, 0.5 * 0.5, "the line of a series");
    assert_all_alpha(&fills, 0.8, "the fill of a series");
    let markers = marker_instances(&leaves(&scene), plain);
    assert_eq!(markers.len(), 3, "every point has its marker");
    for marker in markers {
        assert_alpha(marker.face.expect("a face").a, 1.0, "a marker face");
        assert_alpha(
            marker.edge.expect("an edge").a,
            0.5,
            "a marker edge that follows the line",
        );
    }

    let (_, strokes) = alphas(&scene, segments);
    assert_eq!(strokes.len(), 2, "each segment is drawn: {strokes:?}");
    assert_all_alpha(&strokes, 0.25, "a segment coloured by data");
}

// Why: arrows drawn over a field hide it unless they can be faded, so the opacity of the line of a quiver must
// multiply the alpha of the colour of every arrow; an opacity of 0 draws no arrow at all, as it draws no isoline of
// a contour, and warns about nothing.
#[test]
fn a_quiver_fades_its_arrows_by_the_opacity_of_its_line() {
    let arrows = |opacity: f64| {
        let mut fx = Fx::new();
        let ax = fx.axes2d(0, 0);
        let quiver = fx.quiver(
            ax,
            &[0.0, 1.0],
            &[0.0, 1.0],
            None,
            &[1.0, 0.5],
            &[0.5, 1.0],
            None,
        );
        quiver_line(&mut fx, ax, |line| {
            line.colour = ColourSpec::Rgba { colour: HALF_BLUE };
            line.opacity = opacity;
        });
        let figure = fx.build();
        assert_eq!(figure.validate().errors, vec![]);
        let scene = compile_figure(&figure);
        assert!(scene.warnings.is_empty(), "{:?}", scene.warnings);
        alphas(&scene, quiver)
    };
    let (fills, strokes) = arrows(0.4);
    assert!(fills.is_empty(), "an arrow is stroked: {fills:?}");
    assert_all_alpha(&strokes, 0.5 * 0.4, "an arrow");
    let (_, opaque) = arrows(1.0);
    assert!(
        !opaque.is_empty() && opaque.iter().all(|&a| a == 0.5),
        "an opacity of 1 leaves the alpha of the colour exactly: {opaque:?}"
    );
    let (fills, strokes) = arrows(0.0);
    assert!(
        fills.is_empty() && strokes.is_empty(),
        "no arrow is drawn: {strokes:?}"
    );
}

// Why: the legend key of an artist should look like the artist, so the line sample of a series and the arrow of a
// quiver are faded by the opacity of their line, as the sample of a contour is.
#[test]
fn the_legend_sample_of_a_series_or_quiver_takes_the_opacity_of_its_line() {
    let mut fx = Fx::new();
    let ax = fx.axes2d(0, 0);
    let series = fx.line(ax, &[0.0, 1.0], &[0.0, 1.0], None, |s| {
        s.label = text("series").map(Label::new);
        s.line.colour = ColourSpec::Rgba { colour: HALF_BLUE };
        s.line.opacity = 0.5;
    });
    let quiver = fx.quiver(ax, &[0.5], &[0.5], None, &[0.1], &[0.1], None);
    match fx.ax(ax).artists.last_mut() {
        Some(Artist::Quiver(q)) => q.label = text("quiver").map(Label::new),
        other => panic!("expected a quiver, found {other:?}"),
    }
    quiver_line(&mut fx, ax, |line| {
        line.colour = ColourSpec::Rgba { colour: RED };
        line.opacity = 0.25;
    });
    fx.ax(ax).legend = Some(Legend::Inside(InsideLegend {
        location: LegendLocation::NorthEast,
        frame: Frame { visible: true },
        ..InsideLegend::default()
    }));
    let scene = compile_figure(&fx.build());
    let (_, strokes) = sample_alphas(&scene, ax, series);
    assert_all_alpha(&strokes, 0.5 * 0.5, "the line sample of a series");
    let (_, strokes) = sample_alphas(&scene, ax, quiver);
    assert_all_alpha(&strokes, 0.25, "the arrow of a quiver");
}

// ---------------------------------------------------------------------------------
// The visibility of each part
// ---------------------------------------------------------------------------------

/// The colours that an artist fills with and the colours that it strokes with, each list sorted. The pixels of an
/// image count as fills, so that faces count however they are drawn.
fn part_colours(scene: &Scene, id: NodeId) -> (Vec<[u8; 4]>, Vec<[u8; 4]>) {
    let bytes = |c: ironlab_scene::display::Rgba| {
        [c.r, c.g, c.b, c.a].map(|channel| (channel * 255.0).round() as u8)
    };
    let drawn = from_source(&leaves(scene), id);
    let mut fills: Vec<[u8; 4]> = drawn
        .iter()
        .filter_map(Leaf::path)
        .filter_map(|p| p.fill.as_ref().map(|f| bytes(f.colour)))
        .collect();
    for image in drawn.iter().filter_map(Leaf::image) {
        for row in 0..image.height as usize {
            for column in 0..image.width as usize {
                fills.push(pixel(image, row, column));
            }
        }
    }
    let mut strokes: Vec<[u8; 4]> = drawn
        .iter()
        .filter_map(Leaf::path)
        .filter_map(|p| p.stroke.as_ref().map(|s| bytes(s.colour)))
        .collect();
    fills.sort_unstable();
    strokes.sort_unstable();
    (fills, strokes)
}

/// Whether the area of an artist (its fill or its faces) and its line (its line or its edges) are visible.
#[derive(Clone, Copy)]
struct Shown {
    area: bool,
    line: bool,
}

/// Adds one artist of the named kind whose area and line are both styled away from their defaults, visible as
/// `shown` says, and returns its identifier.
fn two_part_artist(fx: &mut Fx, ax: NodeId, kind: &str, shown: Shown) -> NodeId {
    let blue = ColourSpec::Rgba { colour: HALF_BLUE };
    let red = ColourSpec::Rgba { colour: RED };
    match kind {
        "series" => fx.line(ax, &[0.0, 1.0, 2.0], &[1.0, 2.0, 1.0], None, |s| {
            s.base = Some(0.0);
            s.fill.colour = red;
            s.fill.visible = shown.area;
            s.line.colour = blue;
            s.line.visible = shown.line;
        }),
        "stairs" => fx.stairs(ax, &[0.0, 1.0, 2.0], &[1.0, 2.0], |s| {
            s.base = Some(0.0);
            s.fill.colour = red;
            s.fill.visible = shown.area;
            s.line.colour = blue;
            s.line.visible = shown.line;
        }),
        "bar" => fx.bar(ax, &[0.0, 1.0], &[1.0, 2.0], |b, _| {
            b.face.colour = red;
            b.face.visible = shown.area;
            b.edge.colour = blue;
            b.edge.visible = shown.line;
        }),
        "contour" => fx.contour(
            ax,
            &X,
            &Y,
            |x, y| x + y,
            |c| {
                c.levels = Some(Levels::Explicit {
                    values: vec![1.0, 2.0],
                });
                c.fill.visible = shown.area;
                c.line.colour = blue;
                c.line.visible = shown.line;
            },
        ),
        "surface" => fx.surface(
            ax,
            &X,
            &Y,
            |x, y| x + y,
            |s| {
                s.face.colour = red;
                s.face.visible = shown.area;
                s.edge.colour = blue;
                s.edge.visible = shown.line;
            },
        ),
        "cells" => {
            let scale = fx.axes_scale(ax);
            fx.cells(ax, vec![1, 2], vec![0.0, 1.0], Some(scale), |c, _| {
                c.face.visible = shown.area;
                c.edge.colour = blue;
                c.edge.visible = shown.line;
            })
        }
        other => panic!("no artist of the kind {other}"),
    }
}

// Why: a part is hidden to show the other alone (a filled histogram without its outline, a wireframe surface, the
// bands of a contour without isolines), so hiding one part must remove exactly what that part draws and leave the
// other part as it was, colour for colour; and with both hidden the artist draws nothing. A hidden part that still
// drew, or that took the other part with it, would make the visibility of a part mean something else on each artist.
#[test]
fn hiding_a_part_removes_that_part_alone_on_every_artist() {
    for kind in ["series", "stairs", "bar", "contour", "surface", "cells"] {
        let drawn = |shown: Shown| {
            let mut fx = Fx::new();
            let ax = fx.axes2d(0, 0);
            let id = two_part_artist(&mut fx, ax, kind, shown);
            let figure = fx.build();
            assert_eq!(figure.validate().errors, vec![], "{kind}");
            part_colours(&compile_figure(&figure), id)
        };
        let (fills, strokes) = drawn(Shown {
            area: true,
            line: true,
        });
        assert!(!fills.is_empty(), "the area of the {kind} is drawn");
        assert!(!strokes.is_empty(), "the line of the {kind} is drawn");

        let (without_area, lines_alone) = drawn(Shown {
            area: false,
            line: true,
        });
        assert_eq!(without_area, Vec::<[u8; 4]>::new(), "{kind}: a hidden area");
        assert_eq!(
            lines_alone, strokes,
            "{kind}: the line beside a hidden area"
        );

        let (areas_alone, without_line) = drawn(Shown {
            area: true,
            line: false,
        });
        assert_eq!(without_line, Vec::<[u8; 4]>::new(), "{kind}: a hidden line");
        assert_eq!(areas_alone, fills, "{kind}: the area beside a hidden line");

        let (no_area, no_line) = drawn(Shown {
            area: false,
            line: false,
        });
        assert!(
            no_area.is_empty() && no_line.is_empty(),
            "{kind}: both parts are hidden"
        );
    }
}

// Why: the line is the only part of a quiver, and the line of a series is one of three (with its markers and its
// fill), so hiding it must draw no arrow, and must leave the markers of a series, which are not part of the line,
// where they were.
#[test]
fn hiding_the_line_of_a_quiver_or_of_a_series_with_markers_removes_the_line_alone() {
    let mut fx = Fx::new();
    let ax = fx.axes2d(0, 0);
    let quiver = fx.quiver(ax, &[0.5], &[0.5], None, &[0.1], &[0.1], None);
    quiver_line(&mut fx, ax, |line| line.visible = false);
    let series = fx.line(ax, &[0.0, 1.0, 2.0], &[1.0, 2.0, 1.0], None, |s| {
        s.line.visible = false;
        s.line.colour = ColourSpec::Rgba { colour: HALF_BLUE };
        s.marker = ironlab_ir::MarkerStyle {
            visible: true,
            shape: MarkerShape::Circle,
            ..s.marker
        };
    });
    let figure = fx.build();
    assert_eq!(figure.validate().errors, vec![]);
    let scene = compile_figure(&figure);
    assert!(
        from_source(&leaves(&scene), quiver).is_empty(),
        "a quiver with a hidden line draws nothing"
    );
    let (fills, strokes) = part_colours(&scene, series);
    assert!(fills.is_empty() && strokes.is_empty(), "no line is drawn");
    let markers = marker_instances(&leaves(&scene), series);
    assert_eq!(markers.len(), 3, "every point keeps its marker");
    for marker in markers {
        // An automatic marker follows the colour of the line, which the hidden line still holds.
        assert_eq!(
            rgb8(marker.edge.expect("an edge")),
            [0, 0, 255],
            "a marker takes the colour of the hidden line"
        );
    }
}
