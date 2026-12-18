//! Wire types of `ironlab/ir/v0/edit.proto`.

// A oneof of the wire types holds its message by value, as `prost` generates it, so an
// edit that inserts an axes is much larger than the other edits. Transactions are
// decoded into the domain types at once, so the size of the wire types does not matter.
#![expect(
    clippy::large_enum_variant,
    reason = "oneof variants hold their messages by value, as prost generates them"
)]

proto_file! {
    /// An ordered list of edits that are applied to a figure together or not at all.
    message Transaction {
        /// The edits, in the order in which they are applied.
        repeated message Edit edits = 1;
    }

    /// A change to a figure.
    message Edit {
        /// The kind of edit; it must be set.
        oneof kind: EditKind {
            /// Replaces the value of a property of a node.
            Set(EditSet) set_property = 1;
            /// Inserts a data array, a colour scale, an axes, an artist or a panel, with its
            /// subtree.
            Insert(EditInsert) insert_node = 2;
            /// Removes a node and its subtree.
            Remove(EditRemove) remove_node = 3;
            /// Moves a node within its parent or to another parent.
            Move(EditMove) move_node = 4;
            /// Appends entries to a data array along its first dimension.
            AppendData(EditAppendData) append_data = 6;
            /// Replaces the values of an existing data array.
            ReplaceData(EditReplaceData) replace_data = 8;
        }
        /// The numbers and names of the edits that created and removed data arrays before
        /// data arrays were nodes, which are now inserted and removed as nodes.
        reserved 5, 7, put_data, remove_data;
    }

    /// Replaces the value of a property of a node.
    message EditSet {
        /// The identifier of the node; it must be present.
        optional uint64 node = 1;
        /// The path of the property within the node: Protocol Buffers field names
        /// separated by dots, such as `x.limits.min`; it must be a valid path.
        string path = 2;
        /// The new value; it must be present.
        message Value value = 3;
    }

    /// Inserts a data array, a colour scale, an axes or a panel into the figure, or an
    /// artist into an axes, with its subtree.
    message EditInsert {
        /// The identifier of the parent: the figure for a data array, a colour scale, an
        /// axes or a panel, or an axes for an artist; it must be present.
        optional uint64 parent = 1;
        /// The position in the parent's list; absent to append.
        optional uint32 index = 2;
        /// The node to insert; it must be present.
        message Node node = 3;
    }

    /// Removes a node and its subtree.
    message EditRemove {
        /// The identifier of the data array, axes, artist or panel; it must be present.
        optional uint64 node = 1;
    }

    /// Moves a data array, an axes or a panel within the figure, or an artist within its
    /// axes or to another axes.
    message EditMove {
        /// The identifier of the data array, axes, artist or panel; it must be present.
        optional uint64 node = 1;
        /// The identifier of the new parent; it must be present.
        optional uint64 parent = 2;
        /// The position in the new parent's list after the node is removed from its old
        /// position; absent to append.
        optional uint32 index = 3;
    }

    /// Replaces the values of an existing data array, which keeps its identifier and its
    /// name.
    message EditReplaceData {
        /// The identifier of the data array; it must be present.
        optional uint64 node = 1;
        /// The new values; it must be present.
        message NdArray array = 2;
    }

    /// Appends entries to an existing data array along its first dimension.
    message EditAppendData {
        /// The identifier of the data array; it must be present.
        optional uint64 node = 1;
        /// The entries to append; it must be present.
        message NdArray array = 2;
        /// The number of entries along the first dimension to keep after appending,
        /// counted from the end; absent to keep every entry.
        optional uint64 retain = 3;
    }

    /// A node that can be inserted into a figure, with its subtree.
    message Node {
        /// The kind of node; it must be set.
        oneof kind: NodeKind {
            /// An axes with its artists.
            Axes(Axes) axes = 1;
            /// An artist.
            Artist(Artist) artist = 2;
            /// A panel.
            Panel(Panel) panel = 4;
            /// A data array.
            DataArray(DataArray) data_array = 5;
            /// A colour scale.
            ColourScale(ColourScale) colour_scale = 6;
        }
        /// The number and name of the legend panel, which a panel holding a legend
        /// replaced.
        reserved 3, panel_legend;
    }

    /// The value of a property.
    message Value {
        /// The type of value; it must be set.
        oneof kind: ValueKind {
            /// No value: an optional property is cleared.
            Unset(ValueUnset) unset = 1;
            /// A boolean.
            Bool(ValueBool) bool_value = 2;
            /// An unsigned 32-bit integer.
            Uint32(ValueUint32) uint32_value = 3;
            /// A double-precision number.
            Double(ValueDouble) double_value = 4;
            /// A single-precision number: a component of a colour.
            Float(ValueFloat) float_value = 5;
            /// A string.
            String(ValueString) string_value = 6;
            /// A list of double-precision numbers.
            Doubles(ValueDoubles) doubles_value = 8;
            /// A text.
            Text(ValueText) text_value = 9;
            /// How the source of a text is interpreted.
            Interpreter(ValueInterpreter) interpreter_value = 10;
            /// The physical size of a figure.
            FigureSize(ValueFigureSize) figure_size_value = 11;
            /// A bundled font set.
            FontSetId(ValueFontSetId) font_set_id_value = 12;
            /// A colour.
            Colour(ValueColour) colour_value = 13;
            /// The tile layout of a figure.
            TileLayout(ValueTileLayout) tile_layout_value = 14;
            /// The axis links of a figure.
            Links(ValueLinks) links_value = 15;
            /// The named parameters of a figure.
            Parameters(ValueParameters) parameters_value = 16;
            /// The cells occupied by an axes.
            Cell(ValueCell) cell_value = 17;
            /// The projection of an axes.
            Projection(ValueProjection) projection_value = 18;
            /// The camera view of a three-dimensional axes.
            View3d(ValueView3d) view3d_value = 19;
            /// A coordinate axis.
            Axis(ValueAxis) axis_value = 20;
            /// The scale of a coordinate axis.
            Scale(ValueScale) scale_value = 21;
            /// A range of data values.
            Limits(ValueLimits) limits_value = 22;
            /// A colourmap name.
            ColourmapName(ValueColourmapName) colourmap_name_value = 23;
            /// A legend.
            Legend(ValueLegend) legend_value = 24;
            /// The placement of a legend.
            LegendLocation(ValueLegendLocation) legend_location_value = 25;
            /// How a colour is chosen.
            ColourSpec(ValueColourSpec) colour_spec_value = 26;
            /// The style of a stroked line.
            LineStyle(ValueLineStyle) line_style_value = 27;
            /// A dash pattern.
            DashStyle(ValueDashStyle) dash_style_value = 28;
            /// The style of markers.
            MarkerStyle(ValueMarkerStyle) marker_style_value = 29;
            /// A marker shape.
            MarkerShape(ValueMarkerShape) marker_shape_value = 30;
            /// The grid of a contour or surface.
            Grid(ValueGrid) grid_value = 33;
            /// The levels of a contour.
            Levels(ValueLevels) levels_value = 34;
            /// The placement of a contour in three-dimensional axes.
            ContourPlacement(ValueContourPlacement) contour_placement_value = 35;
            /// The scaling of quiver arrows.
            QuiverScale(ValueQuiverScale) quiver_scale_value = 36;
            /// The placement of an image in its axes.
            ImagePlacement(ValueImagePlacement) image_placement_value = 37;
            /// The centres of the first and last pixels of an image along an axis.
            PixelRange(ValuePixelRange) pixel_range_value = 38;
            /// The plane of an image.
            ImagePlane(ValueImagePlane) image_plane_value = 39;
            /// What is drawn for a value that a colour scale cannot place.
            OutOfRange(ValueOutOfRange) out_of_range_value = 40;
            /// The tags of a figure.
            Strings(ValueStrings) strings_value = 41;
            /// A legend drawn inside the plot area of its axes.
            InsideLegend(ValueInsideLegend) inside_legend_value = 42;
            /// How the entries of a legend are arranged in columns.
            LegendEntryLayout(ValueLegendEntryLayout) legend_entry_layout_value = 43;
            /// The number of columns of a legend.
            LegendEntryColumns(ValueLegendEntryColumns) legend_entry_columns_value = 44;
            /// The order in which the entries of a legend fill its columns.
            LegendEntryOrder(ValueLegendEntryOrder) legend_entry_order_value = 45;
            /// A reference to a node, such as the data array of an artist or the panel
            /// named by the legend of an axes.
            NodeId(ValueNodeId) node_id_value = 46;
            /// Where the major ticks of an axis are placed.
            Ticks(ValueTicks) ticks_value = 47;
            /// A list of texts.
            Texts(ValueTexts) texts_value = 49;
            /// How the values of one dimension of a series are placed.
            Coords(ValueCoords) coords_value = 50;
            /// A list of sizes of the rows or columns of the tile layout.
            TrackSizes(ValueTrackSizes) track_sizes_value = 51;
            /// The aspect of an axes.
            Aspect(ValueAspect) aspect_value = 52;
            /// How an axes keeps a fixed aspect.
            AspectAdjust(ValueAspectAdjust) aspect_adjust_value = 53;
            /// How the title of an axes is aligned with its plot area.
            TitleAlign(ValueTitleAlign) title_align_value = 54;
            /// The placement of the content of a panel.
            PanelLocation(ValuePanelLocation) panel_location_value = 55;
            /// What a panel holds.
            PanelContent(ValuePanelContent) panel_content_value = 56;
            /// The legend content of a panel.
            PanelLegend(ValuePanelLegend) panel_legend_value = 57;
            /// A category of values that a colour scale cannot place.
            ColourScaleOutOfRange(ValueColourScaleOutOfRange) colour_scale_out_of_range_value = 58;
            /// The kind of a colour scale.
            ColourScaleKind(ValueColourScaleKind) colour_scale_kind_value = 59;
            /// A continuous colour scale.
            ContinuousColourScale(ValueContinuousColourScale) continuous_colour_scale_value = 60;
            /// A discrete colour scale.
            DiscreteColourScale(ValueDiscreteColourScale) discrete_colour_scale_value = 61;
            /// An indexed colour scale.
            IndexedColourScale(ValueIndexedColourScale) indexed_colour_scale_value = 62;
            /// A categorical colour scale.
            CategoricalColourScale(ValueCategoricalColourScale) categorical_colour_scale_value = 63;
            /// The palette of a continuous or discrete colour scale.
            Colourmap(ValueColourmap) colourmap_value = 64;
            /// The space in which a colour scale places values.
            ColourScaleNorm(ValueColourScaleNorm) colour_scale_norm_value = 65;
            /// The band edges of a discrete colour scale.
            ColourScaleLevels(ValueColourScaleLevels) colour_scale_levels_value = 66;
            /// The colourbar content of a panel.
            PanelColourbar(ValuePanelColourbar) panel_colourbar_value = 67;
            /// The direction in which a panel colourbar runs.
            ColourbarOrientation(ValueColourbarOrientation) colourbar_orientation_value = 68;
            /// The colourbar inside an axes.
            InsideColourbar(ValueInsideColourbar) inside_colourbar_value = 69;
            /// The edge along which an inside colourbar lies.
            InsideColourbarSide(ValueInsideColourbarSide) inside_colourbar_side_value = 70;
            /// Where the title of a colour scale is drawn beside a colourbar.
            ColourbarTitlePlacement(ValueColourbarTitlePlacement) colourbar_title_placement_value = 71;
            /// The direction in which bars and stairs extend.
            Orientation(ValueOrientation) orientation_value = 72;
            /// The steps of stairs.
            StairsData(ValueStairsData) stairs_data_value = 77;
            /// Where the step of stairs through samples occurs.
            StepAt(ValueStepAt) step_at_value = 78;
            /// The edges of the columns or rows of cells.
            CellEdges(ValueCellEdges) cell_edges_value = 79;
            /// The fractions of the extent of each cell left empty.
            CellGap(ValueCellGap) cell_gap_value = 80;
            /// A number given once for every bar of a series or once per bar.
            PerBar(ValuePerBar) per_bar_value = 81;
            /// How wide each bar of a series is.
            BarWidth(ValueBarWidth) bar_width_value = 82;
            /// How far the centre of each bar of a series lies from its position.
            BarOffset(ValueBarOffset) bar_offset_value = 83;
            /// How the bins of a histogram of one dimension were made.
            Binning(ValueBinning) binning_value = 84;
            /// How the bins of a histogram of two dimensions were made.
            Binning2d(ValueBinning2d) binning2d_value = 85;
            /// How the bins of a histogram were specified.
            Bins(ValueBins) bins_value = 86;
            /// A named rule that chooses the number of bins of a histogram.
            BinRule(ValueBinRule) bin_rule_value = 87;
            /// How the counts of the bins of a histogram are normalised.
            HistNorm(ValueHistNorm) hist_norm_value = 88;
            /// An unsigned 64-bit integer.
            Uint64(ValueUint64) uint64_value = 89;
            /// How much heavier than designed a figure is drawn.
            Embolden(ValueEmbolden) embolden_value = 90;
            /// How the angles of a polar or cylindrical axes are measured and placed.
            PolarView(ValuePolarView) polar_view_value = 91;
            /// How the two angles of a spherical axes are measured.
            SphericalView(ValueSphericalView) spherical_view_value = 92;
            /// The data units of an angle.
            AngleUnits(ValueAngleUnits) angle_units_value = 93;
            /// How the polar angle of a spherical axes is measured.
            PolarAngle(ValuePolarAngle) polar_angle_value = 94;
            /// The side of the plot on which an axis is drawn.
            AxisSide(ValueAxisSide) axis_side_value = 95;
            /// A filled area.
            FillStyle(ValueFillStyle) fill_style_value = 96;
            /// The labels written at the major ticks of an axis.
            TickLabels(ValueTickLabels) tick_labels_value = 97;
            /// What the tick labels of an axis say.
            TickLabelText(ValueTickLabelText) tick_label_text_value = 98;
            /// The line of an axis.
            AxisLine(ValueAxisLine) axis_line_value = 99;
            /// The marks drawn at the major ticks of an axis.
            TickMarks(ValueTickMarks) tick_marks_value = 100;
            /// The grid lines drawn at the major ticks of an axis.
            GridLines(ValueGridLines) grid_lines_value = 101;
            /// A title of a figure, an axes, a panel or a colour scale.
            Title(ValueTitle) title_value = 102;
            /// A label of an axis or an artist.
            Label(ValueLabel) label_value = 103;
            /// The frame of an axes or a legend.
            Frame(ValueFrame) frame_value = 104;
            /// The key of an out-of-range category of a colour scale.
            Key(ValueKey) key_value = 105;
        }
        /// The number and name of the reference to a data array, which is now a
        /// reference to a node.
        reserved 7, data_id_value;
        /// The numbers and names of the size and colour of a scatter, which a series
        /// replaced with references to its size and colour data.
        reserved 31, 32, scatter_size_value, scatter_colour_value;
        /// The numbers and names of the base, slot, group and layout of bars, which the
        /// per-bar number, the width and the offset replaced when grouping became a helper
        /// of the facade.
        reserved 73, 74, 75, 76, bar_base_value, bar_slot_value, bar_group_value,
            bar_layout_value;
        /// The number of the tick labels that had a kind of their own.
        reserved 48;
    }

    /// A list of sizes of the rows or columns of the tile layout.
    message ValueTrackSizes {
        /// The sizes, which may be empty.
        repeated message TrackSize sizes = 1;
    }

    /// No value: an optional property is cleared.
    message ValueUnset {}

    /// A boolean value.
    message ValueBool {
        /// The value; it must be present.
        optional bool value = 1;
    }

    /// An unsigned 32-bit integer value.
    message ValueUint32 {
        /// The value; it must be present.
        optional uint32 value = 1;
    }

    /// A double-precision number value.
    message ValueDouble {
        /// The value; it must be present.
        optional double value = 1;
    }

    /// A single-precision number value.
    message ValueFloat {
        /// The value; it must be present.
        optional float value = 1;
    }

    /// A string value.
    message ValueString {
        /// The value, which may be empty.
        string value = 1;
    }

    /// A list of double-precision numbers.
    message ValueDoubles {
        /// The values, which may be empty.
        repeated double values = 1;
    }

    /// A list of strings.
    message ValueStrings {
        /// The values, in order, which may be empty.
        repeated string values = 1;
    }

    /// A text value.
    message ValueText {
        /// The text; it must be present.
        message Text value = 1;
    }

    /// An interpreter value.
    message ValueInterpreter {
        /// The interpreter; it must be specified.
        enum Interpreter value = 1;
    }

    /// A figure size value.
    message ValueFigureSize {
        /// The size; it must be present.
        message FigureSize value = 1;
    }

    /// An embolden value.
    message ValueEmbolden {
        /// The step; it must be specified.
        enum Embolden value = 1;
    }

    /// A font set value.
    message ValueFontSetId {
        /// The font set; it must be specified.
        enum FontSetId value = 1;
    }

    /// A colour value.
    message ValueColour {
        /// The colour; it must be present.
        message Colour value = 1;
    }

    /// A tile layout value.
    message ValueTileLayout {
        /// The layout; it must be present.
        message TileLayout value = 1;
    }

    /// The axis links of a figure.
    message ValueLinks {
        /// The links, which may be empty.
        repeated message AxisLink links = 1;
    }

    /// The named parameters of a figure.
    message ValueParameters {
        /// The parameters keyed by name, which may be empty.
        map<string, message Parameter> parameters = 1;
    }

    /// A cell value.
    message ValueCell {
        /// The cell; it must be present.
        message Cell value = 1;
    }

    /// A projection value.
    message ValueProjection {
        /// The projection; it must be present.
        message Projection value = 1;
    }

    /// A three-dimensional view value.
    message ValueView3d {
        /// The view; it must be present.
        message View3d value = 1;
    }

    /// A polar view value.
    message ValuePolarView {
        /// The view; it must be present.
        message PolarView value = 1;
    }

    /// A spherical view value.
    message ValueSphericalView {
        /// The view; it must be present.
        message SphericalView value = 1;
    }

    /// An angle units value.
    message ValueAngleUnits {
        /// The units; it must be present.
        message AngleUnits value = 1;
    }

    /// A polar angle convention value.
    message ValuePolarAngle {
        /// The convention; it must be specified.
        enum PolarAngle value = 1;
    }

    /// An axis side value.
    message ValueAxisSide {
        /// The side; it must be specified.
        enum AxisSide value = 1;
    }

    /// A coordinate axis value.
    message ValueAxis {
        /// The axis; it must be present.
        message Axis value = 1;
    }

    /// A scale value.
    message ValueScale {
        /// The scale; it must be specified.
        enum Scale value = 1;
    }

    /// A limits value.
    message ValueLimits {
        /// The limits; it must be present.
        message Limits value = 1;
    }

    /// A colourmap name value.
    message ValueColourmapName {
        /// The colourmap name; it must be specified.
        enum ColourmapName value = 1;
    }

    /// A legend value.
    message ValueLegend {
        /// The legend; it must be present.
        message Legend value = 1;
    }

    /// A legend location value.
    message ValueLegendLocation {
        /// The location; it must be specified.
        enum LegendLocation value = 1;
    }

    /// A panel location value.
    message ValuePanelLocation {
        /// The location; it must be specified.
        enum PanelLocation value = 1;
    }

    /// A panel content value.
    message ValuePanelContent {
        /// The content; it must be present.
        message PanelContent value = 1;
    }

    /// A panel legend value.
    message ValuePanelLegend {
        /// The legend; it must be present.
        message PanelLegend value = 1;
    }

    /// An inside legend value.
    message ValueInsideLegend {
        /// The inside legend; it must be present.
        message InsideLegend value = 1;
    }

    /// A legend entry layout value.
    message ValueLegendEntryLayout {
        /// The layout; it must be present.
        message LegendEntryLayout value = 1;
    }

    /// A legend columns value.
    message ValueLegendEntryColumns {
        /// The number of columns; it must be present.
        message LegendEntryColumns value = 1;
    }

    /// A legend entry order value.
    message ValueLegendEntryOrder {
        /// The order; it must be specified.
        enum LegendEntryOrder value = 1;
    }

    /// A reference to a node.
    message ValueNodeId {
        /// The node identifier; it must be present.
        optional uint64 value = 1;
    }

    /// An aspect value.
    message ValueAspect {
        /// The aspect; it must be present.
        message Aspect value = 1;
    }

    /// An aspect adjustment value.
    message ValueAspectAdjust {
        /// The adjustment; it must be specified.
        enum AspectAdjust value = 1;
    }

    /// A title alignment value.
    message ValueTitleAlign {
        /// The alignment; it must be specified.
        enum TitleAlign value = 1;
    }

    /// A list of texts value.
    message ValueTexts {
        /// The texts.
        repeated message Text values = 1;
    }

    /// A ticks value.
    message ValueTicks {
        /// The ticks; it must be present.
        message Ticks value = 1;
    }

    /// A tick labels value.
    message ValueTickLabels {
        /// The tick labels; it must be present.
        message TickLabels value = 1;
    }

    /// A title value.
    message ValueTitle {
        /// The title; it must be present.
        message Title value = 1;
    }

    /// A label value.
    message ValueLabel {
        /// The label; it must be present.
        message Label value = 1;
    }

    /// A tick label text value.
    message ValueTickLabelText {
        /// What the tick labels say; it must be present.
        message TickLabelText value = 1;
    }

    /// An axis line value.
    message ValueAxisLine {
        /// The axis line; it must be present.
        message AxisLine value = 1;
    }

    /// A tick marks value.
    message ValueTickMarks {
        /// The tick marks; it must be present.
        message TickMarks value = 1;
    }

    /// A grid lines value.
    message ValueGridLines {
        /// The grid lines; it must be present.
        message GridLines value = 1;
    }

    /// A frame value.
    message ValueFrame {
        /// The frame; it must be present.
        message Frame value = 1;
    }

    /// A key value.
    message ValueKey {
        /// The key; it must be present.
        message Key value = 1;
    }

    /// A colour specification value.
    message ValueColourSpec {
        /// The colour specification; it must be present.
        message ColourSpec value = 1;
    }

    /// A line style value.
    message ValueLineStyle {
        /// The line style; it must be present.
        message LineStyle value = 1;
    }

    /// A fill style value.
    message ValueFillStyle {
        /// The fill style; it must be present.
        message FillStyle value = 1;
    }

    /// A dash style value.
    message ValueDashStyle {
        /// The dash style; it must be specified.
        enum DashStyle value = 1;
    }

    /// A coordinates value.
    message ValueCoords {
        /// How the values are placed; it must be specified.
        enum Coords value = 1;
    }

    /// A marker style value.
    message ValueMarkerStyle {
        /// The marker style; it must be present.
        message MarkerStyle value = 1;
    }

    /// A marker shape value.
    message ValueMarkerShape {
        /// The marker shape; it must be specified.
        enum MarkerShape value = 1;
    }

    /// A grid value.
    message ValueGrid {
        /// The grid; it must be present.
        message Grid value = 1;
    }

    /// A levels value.
    message ValueLevels {
        /// The levels; it must be present.
        message Levels value = 1;
    }

    /// A contour placement value.
    message ValueContourPlacement {
        /// The placement; it must be present.
        message ContourPlacement value = 1;
    }

    /// A quiver scale value.
    message ValueQuiverScale {
        /// The quiver scale; it must be present.
        message QuiverScale value = 1;
    }

    /// An image placement value.
    message ValueImagePlacement {
        /// The placement; it must be present.
        message ImagePlacement value = 1;
    }

    /// A pixel range value.
    message ValuePixelRange {
        /// The range; it must be present.
        message PixelRange value = 1;
    }

    /// An image plane value.
    message ValueImagePlane {
        /// The plane; it must be present.
        message ImagePlane value = 1;
    }

    /// An out-of-range policy value.
    message ValueOutOfRange {
        /// The policy; it must be present.
        message OutOfRange value = 1;
    }

    /// An out-of-range category of a colour scale.
    message ValueColourScaleOutOfRange {
        /// The category; it must be present.
        message ColourScaleOutOfRange value = 1;
    }

    /// A colour scale kind value.
    message ValueColourScaleKind {
        /// The kind; it must be present.
        message ColourScaleKind value = 1;
    }

    /// A continuous colour scale value.
    message ValueContinuousColourScale {
        /// The scale; it must be present.
        message ContinuousColourScale value = 1;
    }

    /// A discrete colour scale value.
    message ValueDiscreteColourScale {
        /// The scale; it must be present.
        message DiscreteColourScale value = 1;
    }

    /// An indexed colour scale value.
    message ValueIndexedColourScale {
        /// The scale; it must be present.
        message IndexedColourScale value = 1;
    }

    /// A categorical colour scale value.
    message ValueCategoricalColourScale {
        /// The scale; it must be present.
        message CategoricalColourScale value = 1;
    }

    /// A colourmap value.
    message ValueColourmap {
        /// The colourmap; it must be present.
        message Colourmap value = 1;
    }

    /// A colour scale norm value.
    message ValueColourScaleNorm {
        /// The norm; it must be specified.
        enum ColourScaleNorm value = 1;
    }

    /// A colour scale band edges value.
    message ValueColourScaleLevels {
        /// The band edges; it must be present.
        message ColourScaleLevels value = 1;
    }

    /// A panel colourbar value.
    message ValuePanelColourbar {
        /// The colourbar; it must be present.
        message PanelColourbar value = 1;
    }

    /// A colourbar orientation value.
    message ValueColourbarOrientation {
        /// The orientation; it must be specified.
        enum ColourbarOrientation value = 1;
    }

    /// An inside colourbar value.
    message ValueInsideColourbar {
        /// The colourbar; it must be present.
        message InsideColourbar value = 1;
    }

    /// An inside colourbar side value.
    message ValueInsideColourbarSide {
        /// The side; it must be specified.
        enum InsideColourbarSide value = 1;
    }

    /// A colourbar title placement value.
    message ValueColourbarTitlePlacement {
        /// The placement; it must be specified.
        enum ColourbarTitlePlacement value = 1;
    }

    /// An orientation of bars or stairs.
    message ValueOrientation {
        /// The orientation; it must be specified.
        enum Orientation value = 1;
    }

    /// A number given once for every bar or once per bar.
    message ValuePerBar {
        /// The number; it must be present.
        message PerBar value = 1;
    }

    /// A width of bars.
    message ValueBarWidth {
        /// The width; it must be present.
        message BarWidth value = 1;
    }

    /// An offset of bars.
    message ValueBarOffset {
        /// The offset; it must be present.
        message BarOffset value = 1;
    }

    /// A binning record of one dimension.
    message ValueBinning {
        /// The record; it must be present.
        message Binning value = 1;
    }

    /// A binning record of two dimensions.
    message ValueBinning2d {
        /// The record; it must be present.
        message Binning2d value = 1;
    }

    /// A specification of bins.
    message ValueBins {
        /// The bins; they must be present.
        message Bins value = 1;
    }

    /// A rule that chooses the number of bins.
    message ValueBinRule {
        /// The rule; it must be specified.
        enum BinRule value = 1;
    }

    /// A normalisation of a histogram.
    message ValueHistNorm {
        /// The normalisation; it must be specified.
        enum HistNorm value = 1;
    }

    /// An unsigned 64-bit integer.
    message ValueUint64 {
        /// The value; it must be present.
        optional uint64 value = 1;
    }

    /// The steps of stairs.
    message ValueStairsData {
        /// The steps; they must be present.
        message StairsData value = 1;
    }

    /// The position of the step of stairs through samples.
    message ValueStepAt {
        /// The position; it must be specified.
        enum StepAt value = 1;
    }

    /// The edges of the columns or rows of cells.
    message ValueCellEdges {
        /// The edges; they must be present.
        message CellEdges value = 1;
    }

    /// The gaps between cells.
    message ValueCellGap {
        /// The gaps; they must be present.
        message CellGap value = 1;
    }
}
