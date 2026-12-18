//! Wire types of `ironlab/ir/v0/axes.proto`.

proto_file! {
    /// A plotting region placed in one or more cells of the figure's tile layout.
    message Axes {
        /// The node identifier of the axes, unique within the figure.
        optional uint64 id = 1;
        /// The cells of the figure's tile layout that the axes occupies.
        message Cell cell = 2;
        /// Whether the axes is two- or three-dimensional, Cartesian or angular, with its
        /// views.
        message Projection projection = 3;
        /// The number of the title that was a text of its own.
        reserved 4;
        /// The horizontal axis in 2D, or the first horizontal axis in 3D.
        message Axis x = 5;
        /// The vertical axis in 2D, or the second horizontal axis in 3D.
        message Axis y = 6;
        /// The vertical axis in 3D; ignored by 2D axes.
        message Axis z = 7;
        /// The number and name of the flag that drew the full outline of the plot box,
        /// which the frame replaced.
        reserved 8, r#box;
        /// The legend; absent when no legend is shown.
        message Legend legend = 11;
        /// The artists drawn in this axes, in drawing order.
        repeated message Artist artists = 12;
        /// The number and name of the alignment of the title, which the title now
        /// holds.
        reserved 13, title_align;
        /// The ratios of the length of one data unit of y, and of z, to that of x.
        message Aspect aspect = 14;
        /// How a fixed aspect is kept.
        enum AspectAdjust aspect_adjust = 15;
        /// The colourbar drawn inside the plot area; absent when the axes shows none.
        message InsideColourbar colourbar = 16;
        /// The numbers and names of the colourmap and colour limits of the axes, which
        /// colour scales replaced.
        reserved 9, 10, colourmap, clim;
        /// The title drawn above the axes; absent when there is no title.
        message Title title = 17;
        /// The frame of the axes, the full outline of the plot box; absent means a
        /// visible frame.
        message Frame frame = 18;
    }

    /// A colourbar drawn inside the plot area of an axes, along one of its edges.
    message InsideColourbar {
        /// The node identifier of the colour scale that the bar shows; it must be present.
        optional uint64 colour_scale = 1;
        /// The edge of the plot area along which the bar lies.
        enum InsideColourbarSide side = 2;
        /// The length of the bar and its keys as a fraction of the edge; absent means 0.8.
        optional double length = 3;
        /// Where the title of the scale is drawn beside the bar.
        enum ColourbarTitlePlacement title_placement = 4;
        /// Whether the colourbar is drawn; absent means visible.
        optional bool visible = 5;
    }

    /// The edge of the plot area along which an inside colourbar lies.
    enum InsideColourbarSide {
        /// Along the bottom edge, horizontal.
        South = 1;
        /// Along the top edge, horizontal.
        North = 2;
        /// Along the right edge, vertical.
        East = 3;
        /// Along the left edge, vertical.
        West = 4;
    }

    /// Where the title of a colour scale is drawn beside a colourbar of the scale.
    enum ColourbarTitlePlacement {
        /// Beyond the tick labels, centred on the bar, reading from bottom to top beside a
        /// vertical bar.
        Along = 1;
        /// As an upright heading beside the bar.
        Above = 2;
    }

    /// The ratios of the length of one data unit of y, and of z, to that of one data unit
    /// of x; on a logarithmic axis the data unit is one decade.
    message Aspect {
        /// The kind of aspect; unset means the default of the context.
        oneof kind: AspectKind {
            /// The plot area fills its space whatever the ratio.
            Auto(AspectAuto) automatic = 1;
            /// One data unit of y is drawn as long as one data unit of x.
            Equal(AspectEqual) equal = 2;
            /// One data unit of y and of z is drawn a fixed number of times as long as
            /// one of x.
            Ratio(AspectRatio) ratio = 3;
        }
    }

    /// The plot area fills its space whatever the ratio of the data units.
    message AspectAuto {}

    /// One data unit of y is drawn as long as one data unit of x.
    message AspectEqual {}

    /// One data unit of y, and of z, is drawn a fixed number of times as long as one of x.
    message AspectRatio {
        /// How many times as long a unit of y is drawn as a unit of x; finite and positive.
        optional double y = 1;
        /// How many times as long a unit of z is drawn as a unit of x; finite and positive.
        optional double z = 2;
    }

    /// How an axes keeps a fixed aspect.
    enum AspectAdjust {
        /// The limits are kept, and the plot area or the 3D box takes their shape.
        Box = 1;
        /// The plot area or the 3D cube is kept, and limits widen about their centres.
        Limits = 2;
    }

    /// The projection of an axes.
    message Projection {
        /// The kind of projection; unset means the default of the context.
        oneof kind: ProjectionKind {
            /// A two-dimensional Cartesian axes.
            TwoD(ProjectionTwoD) two_d = 1;
            /// A three-dimensional Cartesian axes.
            ThreeD(ProjectionThreeD) three_d = 2;
            /// A two-dimensional polar axes.
            Polar(ProjectionPolar) polar = 3;
            /// A three-dimensional cylindrical axes.
            Cylindrical(ProjectionCylindrical) cylindrical = 4;
            /// A three-dimensional spherical axes.
            Spherical(ProjectionSpherical) spherical = 5;
        }
    }

    /// A two-dimensional Cartesian axes.
    message ProjectionTwoD {}

    /// A three-dimensional Cartesian axes viewed through an orthographic camera.
    message ProjectionThreeD {
        /// The camera view.
        message View3d view3d = 1;
    }

    /// A two-dimensional polar axes, in which x is the angle and y the radius.
    message ProjectionPolar {
        /// How angles are measured and where the sector and the hole lie on the page.
        message PolarView polar = 1;
    }

    /// A three-dimensional cylindrical axes viewed through an orthographic camera, in
    /// which x is the angle, y the radius and z the height along the central axis.
    message ProjectionCylindrical {
        /// The camera view.
        message View3d view3d = 1;
        /// How angles are measured and where angle 0 points.
        message PolarView polar = 2;
    }

    /// A three-dimensional spherical axes viewed through an orthographic camera, in which
    /// x is the azimuth, y the polar angle and z the radius.
    message ProjectionSpherical {
        /// The camera view.
        message View3d view3d = 1;
        /// How the two angles are measured.
        message SphericalView spherical = 2;
    }

    /// How the angles of a polar or cylindrical axes are measured, and where its sector
    /// and hole lie on the page.
    message PolarView {
        /// The data units of the angle carried by x; absent means degrees.
        message AngleUnits angle_units = 1;
        /// The direction on the page in which angle 0 points, in degrees anticlockwise
        /// from east in polar axes, or from the +X edge of the box in cylindrical axes;
        /// absent means 0.
        optional double zero_deg = 2;
        /// The fraction of the rim radius left empty at the centre, at least 0 and less
        /// than 1; absent means 0.
        optional double hole = 3;
        /// The angle, in the data units of x, of the spoke along which the radial tick
        /// labels are drawn; absent means halfway between the first two angular ticks.
        optional double radial_axis_angle = 4;
    }

    /// How the two angles of a spherical axes are measured.
    message SphericalView {
        /// The data units of the azimuth carried by x and of the polar angle carried by
        /// y; absent means degrees.
        message AngleUnits angle_units = 1;
        /// Whether the polar angle is measured up from the X–Y plane or down from +Z.
        enum PolarAngle polar_angle = 2;
    }

    /// The data units of an angle.
    message AngleUnits {
        /// The kind of units; unset means the default of the context.
        oneof kind: AngleUnitsKind {
            /// 360 to a turn.
            Degrees(AngleUnitsDegrees) degrees = 1;
            /// 2π to a turn.
            Radians(AngleUnitsRadians) radians = 2;
            /// A given number to a turn.
            PerTurn(AngleUnitsPerTurn) per_turn = 3;
        }
    }

    /// 360 to a turn; tick labels carry a degree sign.
    message AngleUnitsDegrees {}

    /// 2π to a turn; tick labels are written as multiples of π.
    message AngleUnitsRadians {}

    /// A given number to a turn.
    message AngleUnitsPerTurn {
        /// The number of units in one turn; finite and positive.
        optional double per_turn = 1;
    }

    /// How the polar angle of a spherical axes is measured.
    enum PolarAngle {
        /// The angle above the X–Y plane: 0 on the plane and a quarter turn at +Z.
        Elevation = 1;
        /// The angle down from +Z: 0 at +Z and half a turn at −Z.
        Inclination = 2;
    }

    /// The orthographic camera view of a three-dimensional axes.
    message View3d {
        /// The rotation about the vertical axis in degrees, measured anticlockwise
        /// from the negative y axis when viewed from above.
        optional double azimuth_deg = 1;
        /// The angle of the view direction above the x-y plane in degrees, from -90
        /// to 90.
        optional double elevation_deg = 2;
        /// The magnification of the projected box, where 1 fits the box to the plot
        /// area.
        optional double zoom = 3;
        /// The horizontal offset of the projected box as a fraction of the plot
        /// area's width, increasing to the right.
        optional double pan_x = 4;
        /// The vertical offset of the projected box as a fraction of the plot area's
        /// height, increasing downwards.
        optional double pan_y = 5;
    }

    /// One coordinate axis of an axes.
    message Axis {
        /// The number of the label that was a text of its own.
        reserved 1;
        /// The mapping from data values to positions along the axis.
        enum Scale scale = 2;
        /// The range of data values shown along the axis.
        message Limits limits = 3;
        /// The numbers of the grid flag, the tick labels that had a kind of their own and
        /// the angle of the tick labels, which the parts of the axis replaced.
        reserved 4, 7, 9, tick_label_angle;
        /// Whether the axis runs from its upper limit to its lower limit: from left to
        /// right for a horizontal axis, and from bottom to top for a vertical axis.
        optional bool reverse = 5;
        /// Where the major ticks of the axis are placed.
        message Ticks ticks = 6;
        /// Whether the axis is drawn; absent means visible.
        optional bool visible = 8;
        /// The side of the plot on which the axis is drawn; unspecified means low.
        enum AxisSide side = 10;
        /// The line of the axis; absent means a visible line.
        message AxisLine line = 11;
        /// The marks drawn at the major ticks of the axis; absent means visible marks.
        message TickMarks tick_marks = 12;
        /// The labels written at the major ticks of the axis; absent means visible, level
        /// labels that state the value of each tick.
        message TickLabels tick_labels = 13;
        /// The grid lines drawn at the major ticks of the axis; absent means hidden grid
        /// lines.
        message GridLines grid = 14;
        /// The axis label; absent when there is no label.
        message Label label = 15;
    }

    /// The line of an axis, along which its tick marks stand.
    message AxisLine {
        /// Whether the line is drawn; absent means visible.
        optional bool visible = 1;
    }

    /// The marks drawn at the major ticks of an axis.
    message TickMarks {
        /// Whether the marks are drawn; absent means visible.
        optional bool visible = 1;
    }

    /// The grid lines drawn across the plot at the major ticks of an axis.
    message GridLines {
        /// Whether the grid lines are drawn; absent means hidden.
        optional bool visible = 1;
    }

    /// The side of the plot on which an axis draws its line, tick marks, tick labels and
    /// label, across the direction in which the axis runs on the page.
    enum AxisSide {
        /// The left of the plot for an axis that runs up the page, and the bottom for one
        /// that runs across it.
        Low = 1;
        /// Through the middle of the plot.
        Centre = 2;
        /// The right of the plot for an axis that runs up the page, and the top for one
        /// that runs across it.
        High = 3;
    }

    /// Where the major ticks of an axis are placed.
    message Ticks {
        /// The kind of ticks; unset means the default of the context.
        oneof kind: TicksKind {
            /// The ticks are chosen at round values from the limits and the length of
            /// the axis.
            Auto(TicksAuto) automatic = 1;
            /// A tick at every value origin + k × step within the limits.
            Step(TicksStep) step = 2;
            /// A tick at each of the given values within the limits.
            Values(TicksValues) explicit_values = 3;
        }
    }

    /// The ticks are chosen at round values from the limits and the length of the axis.
    message TicksAuto {}

    /// A tick at every value origin + k × step, for every integer k, within the limits.
    message TicksStep {
        /// The distance between neighbouring ticks, in data units.
        optional double step = 1;
        /// A value at which a tick is placed if it lies within the limits.
        optional double origin = 2;
    }

    /// A tick at each of the given values within the limits.
    message TicksValues {
        /// The tick values.
        repeated double values = 1;
    }

    /// The labels written at the major ticks of an axis, or at the ticks of a colourbar
    /// that shows a colour scale.
    message TickLabels {
        /// Whether the labels are drawn; absent means visible.
        optional bool visible = 1;
        /// What the labels say; absent means the value of each tick.
        message TickLabelText text = 2;
        /// The angle of every label in degrees anticlockwise from horizontal; absent
        /// means 0.
        optional double angle_deg = 3;
    }

    /// What the tick labels of an axis say.
    message TickLabelText {
        /// The kind of text; unset means the default of the context.
        oneof kind: TickLabelTextKind {
            /// Each tick is labelled with its value.
            Auto(TickLabelTextAuto) automatic = 1;
            /// Each tick is labelled with the text at the same position in the list.
            Custom(TickLabelTextCustom) custom = 2;
        }
    }

    /// Each tick is labelled with its value.
    message TickLabelTextAuto {}

    /// Each tick is labelled with the text at the same position in the list.
    message TickLabelTextCustom {
        /// One label per tick value.
        repeated message Text labels = 1;
    }

    /// The mapping from data values to positions along an axis.
    enum Scale {
        /// Positions are proportional to values.
        Linear = 1;
        /// Positions are proportional to the base-10 logarithm of values.
        Log = 2;
    }

    /// A range of data values.
    message Limits {
        /// The kind of range; unset means the default of the context.
        oneof kind: LimitsKind {
            /// The range is computed from the data.
            Auto(LimitsAuto) automatic = 1;
            /// The range is fixed.
            Manual(LimitsManual) manual = 2;
        }
    }

    /// The range is computed from the data.
    message LimitsAuto {}

    /// The range is fixed.
    message LimitsManual {
        /// The lower bound of the range.
        optional double min = 1;
        /// The upper bound of the range.
        optional double max = 2;
    }

    /// The name of a colourmap.
    enum ColourmapName {
        /// The perceptually uniform blue–green–yellow colourmap.
        Viridis = 1;
        /// The perceptually uniform blue–yellow colourmap designed for colour-vision
        /// deficiency.
        Cividis = 2;
        /// The perceptually uniform black–purple–cream colourmap.
        Magma = 3;
        /// The perceptually uniform black–red–yellow colourmap.
        Inferno = 4;
        /// The perceptually uniform blue–purple–yellow colourmap.
        Plasma = 5;
        /// The diverging blue–white–red colourmap.
        Coolwarm = 6;
        /// The linear black–white colourmap.
        Grey = 7;
    }
}
