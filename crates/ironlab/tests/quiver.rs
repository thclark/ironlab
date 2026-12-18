//! Vector field plots: quiver and quiver3.

mod common;

use common::{data, has_error_at, is_3d, parent, quiver};
use ironlab::ir::{ColourSpec, IssueKind, Label, NdArray, Quiver, QuiverScale};
use ironlab::prelude::*;

// WHY: quiver takes four arrays in MATLAB order (x, y, u, v); swapping positions and
// components would draw a wrong but plausible field, so each must reach its own field.
#[test]
fn quiver_maps_positions_and_components_in_matlab_order() {
    let mut fig = Figure::new();
    let id = fig
        .axes(0, 0)
        .quiver([1.0, 2.0], [3.0, 4.0], [5.0, 6.0], [7.0, 8.0])
        .id();
    let q = quiver(&fig, id);
    assert_eq!(data(&fig, q.x), &NdArray::vector(vec![1.0, 2.0]));
    assert_eq!(data(&fig, q.y), &NdArray::vector(vec![3.0, 4.0]));
    assert_eq!(data(&fig, q.u), &NdArray::vector(vec![5.0, 6.0]));
    assert_eq!(data(&fig, q.v), &NdArray::vector(vec![7.0, 8.0]));
    assert_eq!((q.z, q.w), (None, None));
    assert!(!is_3d(parent(&fig, id)));
}

// WHY: the defaults (automatic scale, automatic colour, IR head size) are what MATLAB
// users expect from a bare quiver call.
#[test]
fn quiver_uses_ir_defaults() {
    let mut fig = Figure::new();
    let id = fig.axes(0, 0).quiver([0.0], [0.0], [1.0], [1.0]).id();
    let q = quiver(&fig, id);
    let defaults = Quiver::default();
    assert_eq!(q.scale, QuiverScale::Auto);
    assert_eq!(q.line, defaults.line);
    assert_eq!(q.line.colour, ColourSpec::Auto);
    assert_eq!(q.head_fraction, defaults.head_fraction);
}

// WHY: quiver3 has six arrays in MATLAB order (x, y, z, u, v, w) and must promote the
// axes to 3D.
#[test]
fn quiver3_maps_all_six_arrays_and_promotes_the_axes() {
    let mut fig = Figure::new();
    let id = fig
        .axes(0, 0)
        .quiver3([1.0], [2.0], [3.0], [4.0], [5.0], [6.0])
        .id();
    let q = quiver(&fig, id);
    assert_eq!(data(&fig, q.x).as_f64(), Some(&[1.0][..]));
    assert_eq!(data(&fig, q.y).as_f64(), Some(&[2.0][..]));
    assert_eq!(
        data(&fig, q.z.expect("quiver3 stores z")).as_f64(),
        Some(&[3.0][..])
    );
    assert_eq!(data(&fig, q.u).as_f64(), Some(&[4.0][..]));
    assert_eq!(data(&fig, q.v).as_f64(), Some(&[5.0][..]));
    assert_eq!(
        data(&fig, q.w.expect("quiver3 stores w")).as_f64(),
        Some(&[6.0][..])
    );
    assert!(is_3d(parent(&fig, id)));
    assert!(fig.validate().is_valid());
}

// WHY: scale(f) and no_scale() correspond to MATLAB's quiver(..., scale) and
// quiver(..., 'off'), which change arrow lengths by orders of magnitude.
#[test]
fn scale_options_map_to_quiver_scale() {
    let mut fig = Figure::new();
    let mut ax = fig.axes(0, 0);
    let factor = ax.quiver([0.0], [0.0], [1.0], [0.0]).scale(0.5).id();
    let off = ax.quiver([0.0], [0.0], [1.0], [0.0]).no_scale().id();
    assert_eq!(
        quiver(&fig, factor).scale,
        QuiverScale::Factor { value: 0.5 }
    );
    assert_eq!(quiver(&fig, off).scale, QuiverScale::Off);
}

// WHY: the style setters map to the arrow style used by the renderer.
#[test]
fn quiver_setters_map_to_ir_fields() {
    let mut fig = Figure::new();
    let id = fig
        .axes(0, 0)
        .quiver([0.0], [0.0], [1.0], [0.0])
        .colour(Colour::BLACK)
        .line_width(0.4)
        .head_size(0.2)
        .label("$\\nabla f$")
        .id();
    let q = quiver(&fig, id);
    assert_eq!(
        q.line.colour,
        ColourSpec::Rgba {
            colour: Colour::BLACK
        }
    );
    assert_eq!(q.line.width_pt, 0.4);
    assert_eq!(q.head_fraction, 0.2);
    assert_eq!(q.label, Some(Label::new("$\\nabla f$")));
}

// WHY: component arrays shorter than the positions must be reported, not panic.
#[test]
fn mismatched_quiver_lengths_are_reported_by_validate() {
    let mut fig = Figure::new();
    let id = fig
        .axes(0, 0)
        .quiver([0.0, 1.0], [0.0, 1.0], [1.0], [1.0, 2.0])
        .id();
    assert!(has_error_at(&fig.validate(), IssueKind::ShapeMismatch, id));
}
