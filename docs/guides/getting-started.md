# Getting started

This guide explains how to build figures with IronLAB's Rust API, how to save, load and export them, and how to open them in the interactive viewer. The complete set of properties that a figure can hold is described in the [figure schema reference](../reference/figure-schema.md), and working examples of every plot type are in the [gallery](../gallery/index.md).

## Installation

IronLAB requires Rust 1.95 or later. Add the `ironlab` crate to a project as a Git dependency:

```toml
[dependencies]
ironlab = { git = "https://github.com/thclark/ironlab" }
```

The fonts and the LaTeX mathematics typesetter are compiled into the library, so nothing else needs to be installed. The prelude imports every type and function used in this guide:

```rust
use ironlab::prelude::*;
```

## Figures, tiles and axes

A `Figure` is a page of a fixed physical size. Its properties are set with builder methods when it is created.

```rust
let mut fig = Figure::new()
    .size_mm(160.0, 100.0) // width and height in millimetres (the default)
    .tiles(2, 3)           // a grid of 2 rows and 3 columns of tiles (MATLAB's tiledlayout)
    .title("Overall title") // drawn above all axes (MATLAB's sgtitle)
    .font_size_pt(9.0);    // base font size, from which titles and tick labels are scaled
```

Axes are placed in tiles, numbered from zero starting at the top-left tile.

- `fig.axes(row, col)` returns the axes in that tile, creating a two-dimensional axes if the tile is empty. Calling it again with the same tile returns the same axes.
- `fig.axes3(row, col)` does the same but makes the axes three-dimensional.
- `fig.polar_axes(row, col)` does the same but makes the axes polar, as [polar axes](#polar-axes) describes.
- `fig.axes_span(row, col, row_span, col_span)` returns an axes whose top-left tile is `(row, col)` and makes it cover the given numbers of rows and columns.

Tiles are of equal size by default. `row_weights` and `col_weights` give the rows and columns relative sizes, so that, for example, a wide plot and a narrow [legend panel](legends.md#legend-panels) can share a row; [sizing rows and columns with weights](legends.md#sizing-rows-and-columns-with-weights) explains how weights combine with spans, and `fit_row` and `fit_col` make a row or column as large as the [legend panels it holds](legends.md#fitting-rows-and-columns-to-their-legends).

Each of these returns an `AxesMut` handle. The handle borrows the figure mutably, so it is held only while one axes is being built. An axes is referred to later, for example when linking axes, by the identifier returned from `ax.id()`.

## Plotting functions

Plotting functions are methods of `AxesMut`. They follow MATLAB's names and argument order, store their data in the figure, and return a handle whose setters change the new plot's properties and can be chained. The [equivalent functions](../reference/equivalent-functions.md) page maps the function names of MATLAB, matplotlib and Plotly to IronLAB's. Vectors are passed as anything that can be viewed as a slice of `f64`, such as `Vec<f64>`, `&[f64]` or an array, and are copied into the figure; the identifier of an array that the figure already holds can be passed instead, so that several plots share one array, as [sharing data between plots](#sharing-data-between-plots) describes.

The helper functions `linspace(start, end, n)`, `logspace(start_exp, end_exp, n)` and `meshgrid(&x, &y)` create coordinates as in MATLAB. Gridded data is passed as a `Matrix`, which has one row per y coordinate and one column per x coordinate, so that the value in row `j` and column `i` belongs to the point `(x[i], y[j])`.

```rust
let x = linspace(-1.5, 1.5, 61);
let y = linspace(-1.5, 1.5, 61);
let z = Matrix::from_fn(y.len(), x.len(), |row, col| x[col].powi(2) - y[row].powi(2));
```

### Lines

`plot(x, y)` draws a line through the points `(x[i], y[i])`. The line is solid, 0.75 pt wide and has no markers, and its colour is the next colour of the axes colour order. `plot3(x, y, z)` draws a line in three dimensions and converts the axes to three dimensions.

Every point-plotting function (`plot`, `plot3`, `loglog`, `semilogx`, `semilogy`, `scatter`, `scatter3`, `hline` and `vline`) adds a **series**, a sequence of points drawn as a line through them, a marker at each, or both, and returns its handle, a `SeriesMut`. The functions differ only in the defaults they set, so every setter below applies to a series drawn by any of them: a scatter can be joined by a line, and a line can be given markers sized and coloured by data.

```rust
let mut ax = fig.axes(0, 0);
ax.plot(&x, &y)
    .label("$x^2$")
    .colour(Colour::rgb(0.0, 0.45, 0.7))
    .line_width(1.5)
    .dash(Dash::DashDot)       // Solid, Dashed, Dotted, DashDot, DashDotDot or LongDash; `None` hides the line
    .marker(Marker::Square)    // Circle, Square, Diamond, TriangleUp, TriangleDown, Plus, Cross, Point, VLine, HLine
    .marker_size(5.0)
    .marker_face(Colour::WHITE)
    .marker_edge(Colour::BLACK);
```

Non-finite values (such as `f64::NAN`) break a line into separate pieces.

The markers, their faces and their edges are shown and hidden separately, and a hidden part keeps its style. `marker(shape)` shows the markers and `marker(None)` hides them, keeping their shape. `marker_face(colour)` and `marker_edge(colour)` show the face and the edge in a colour, `filled()` shows the face in the colour of the series, and `marker_face(None)` and `marker_edge(None)` hide them. The edge of a marker is as wide as the line of its series, held between 0.5 pt and 1.5 pt, and 0.5 pt wide when the line is hidden; `line_width` and `dash` keep it so.

A series can fill the area between its line and a constant value of y, its base. `base(y)` sets the base and `fill(colour)` the colour of the fill, which `ColourSpec::Auto` makes the colour of the series; `fill_opacity(a)` fades the fill without fading the line, and `fill(None)` removes the fill. The fill of each unbroken piece of the line is the polygon of its points closed straight down to the base at its first and last points, drawn beneath the line and the markers. The facade does not choose a base, because 0 is the wrong base for data far from 0 and has no place on a logarithmic axis, so a fill set without a base is reported by [`validate`](#validating-a-figure) as `FillWithoutBase`. A fill is drawn only in two-dimensional axes, Cartesian or [polar](#polar-axes).

```rust
ax.plot(&t, &power)
    .base(0.0)
    .fill(ColourSpec::Auto)  // the colour of the series
    .fill_opacity(0.3);
```

### Logarithmic axes

`loglog(x, y)`, `semilogx(x, y)` and `semilogy(x, y)` draw a line as `plot` does and set the scales of the x and y axes to logarithmic, as MATLAB's functions of the same names do. The scale of any axis can also be set directly with `xscale`, `yscale` and `zscale`. Points with a non-positive coordinate on a logarithmic axis are not drawn, and validation warns about them. An image on a logarithmic axis is drawn with each pixel between its pixel edges mapped through the axis, provided that those edges are positive, as described in [images on logarithmic axes](#images-on-logarithmic-axes).

```rust
let f = logspace(0.0, 4.0, 200);
let gain: Vec<f64> = f.iter().map(|f| 1.0 / (1.0 + (f / 100.0).powi(2)).sqrt()).collect();
fig.axes(0, 0).loglog(&f, &gain);
```

### Scatter plots

`scatter(x, y)` draws a marker at each point, and `scatter3(x, y, z)` does so in three dimensions. The series has no line, and its markers are unfilled 4 pt circles in the next colour of the colour order unless changed.

```rust
fig.axes(0, 0)
    .scatter(&x, &y)
    .size_data(&sizes)       // one diameter in points per marker; or .marker_size(6.0) for all markers
    .colour_data(&values)     // one value per marker, mapped through a colour scale; or .colour(Colour::BLACK)
    .marker(Marker::Diamond)
    .filled();
```

`colour_data` colours a line too: with one value per point, each segment of the line is a gradient between the colours of its two points, and with one value per segment, each segment takes a single colour. [Colouring a series by data](colour.md#colouring-a-series-by-data) describes both forms.

### Reference lines and edge markers

A reference line is a line that a reader judges the data against, such as a tolerance, a threshold or the ends of an interval. `hline(y)` draws a horizontal reference line across the whole width of the plot area at the data value `y`, and `vline(x)` draws a vertical one across its whole height at `x`, as matplotlib's `axhline` and `axvline` and MATLAB's `yline` and `xline` do. A reference line is a series like any other: it is dark grey, 0.75 pt wide and solid unless changed, it takes no colour from the colour order, and the usual line setters change its look.

```rust
let mut ax = fig.axes(0, 0);
ax.semilogy(&alpha, &error);
ax.hline(1.0).dash(Dash::Dotted);                 // a tolerance at 1
ax.vline(0.0).dash(Dash::Dotted).colour(Colour::BLACK);
```

A reference line spans the plot area because each of its dimensions is placed in its own coordinates. Along the axis it crosses, its value is data, placed through the limits and the scale of that axis. Along the axis it spans, its values are the fractions 0 and 1 of the plot area, which map to the left and right edges (or the bottom and top edges) whatever the limits, the scale or the pan and zoom of the axis. The data value takes part in the automatic limits of its axis, as it does in matplotlib, so a tolerance above the data is in view without fixing the limits; the fractions take part in none, so the line never stretches the axis it spans.

The same mechanism places any series. Setting `x_coords(Coords::AxesFraction)` or `y_coords(Coords::AxesFraction)` on a series places that dimension as fractions of the plot area, 0 at the left or bottom edge and 1 at the right or top edge, and leaves the other dimension in data coordinates. Setting `clip(false)` lets its marks extend beyond the plot area along the dimension placed as fractions, and only along that dimension: along the dimension in data coordinates the artist stays clipped to the plot area, so a marker at a data value outside the limits is not drawn. `clip(false)` therefore has no effect on a series in data coordinates along both dimensions, and validation warns about it. Together they draw markers along an edge of the axes at data positions, which stay on the edge while a reader pans and zooms. The vertical tick `Marker::VLine` and the horizontal tick `Marker::HLine` are made for this: each is one stroke as long as the marker size.

```rust
// A tick along the top of the axes at every angle where the value is not a number.
let missing: Vec<f64> = alpha
    .iter()
    .zip(&value)
    .filter(|(_, v)| !v.is_finite())
    .map(|(a, _)| *a)
    .collect();
ax.plot(&missing, vec![0.985; missing.len()])
    .y_coords(Coords::AxesFraction)   // 98.5 % of the way up the plot area
    .clip(false)                      // drawn whole where it overhangs the top edge; still clipped in x
    .dash(None)                       // hide the line, leaving the ticks
    .marker(Marker::VLine)
    .colour(Colour::rgb(0.9, 0.62, 0.0));
```

Only a two-dimensional axes has a plot area to take a fraction of, so axes-fraction coordinates in a three-dimensional axes are reported as an error by [validation](#validating-a-figure), and a three-dimensional axes clips every artist to its tile whatever `clip` says. A datatip on such a series in the [viewer](viewer.md#datatips) reports its data coordinate only. The [comparison sheet](../gallery/comparison_sheet.md) in the gallery uses reference lines and edge markers together, and the [categorical strip chart](../gallery/strip_chart.md) uses vertical reference lines across its rows. The reasons for the design are recorded in [ADR 0019](../adrs/0019-axis-direction-ticks-blended-coordinates-and-aspect.md#blended-coordinates-place-a-coordinate-relative-to-the-plot-area).

### Bar charts

`bar(positions, values)` draws one upright bar at each position, and `barh(positions, values)` draws the same bars lying flat, which is how long category names are made readable. A value is the length of its bar from its base, as in Matplotlib and Plotly: each bar runs from 0 by default for the length of its value, and a negative value extends the other way. Each bar is centred on its position and is 0.55 of the **pitch** wide, the pitch being the smallest distance between neighbouring positions, so that 0.45 of the pitch is left between neighbouring bars. The bars take the next colour of the axes colour order and are outlined by a black line 0.5 pt wide. Every bar function returns a `BarMut`.

```rust
let mut ax = fig.axes(0, 0);
ax.bar([0.0, 1.0, 2.0, 3.0], [12.0, 7.5, 9.0, 4.0])
    .label("Revenue")
    .width_pitch(0.7)                 // seven tenths of the pitch; 1 for bars that touch
    .face_colour(Colour::rgb(0.3, 0.5, 0.7))
    .edge_colour(None);                // no outline
ax.xticks([0.0, 1.0, 2.0, 3.0])
    .xtick_labels(["North", "South", "East", "West"]);
```

Categories are not a separate kind of axis: categorical bars stand at the positions 0, 1, …, N − 1 and are named by text tick labels, as above. A bar whose position or value is not finite is not drawn, and the bars beside it keep their places.

A bar series is a primitive: it draws exactly the bars it describes, each from its own width, offset and base, as [ADR 0026](../adrs/0026-bars-are-a-primitive-coloured-as-series-are.md) records. Its setters choose them:

- `width_pitch(f)` makes every bar the fraction `f` of the pitch wide, `width(w)` gives every bar the same width in data units, and `widths(data)` gives each bar a width of its own, which is how a [histogram](#histograms) of unequal bins is drawn.
- `offset_widths(k)` moves every bar `k` of its own widths along the category axis, and `offset(d)` moves it the distance `d` in data units. An offset in widths stays a multiple of the width when the width changes afterwards.
- `base(b)` makes every bar start at `b` rather than 0, so that a negative value hangs down from it, and `base_data(data)` gives each bar a base of its own, which draws floating bars such as ranges or the steps of a waterfall.
- `margin(f)` sets the fraction of the span of the bars that the automatic limits of the value axis add beyond the ends of the bars, 0.05 by default, so that the tallest bar does not touch the box while bars rising from 0 keep 0 at the edge of the axis. A margin of 0 ends the axis at the end of the tallest bar, and manual limits ignore the margin.

```rust
// Ranges from a low to a high value: each bar starts at its low value and is as long as the range.
let low = [2.0, 3.5, 1.0];
let high = [5.0, 6.0, 4.5];
let length: Vec<f64> = low.iter().zip(&high).map(|(l, h)| h - l).collect();
fig.axes(0, 0)
    .bar([0.0, 1.0, 2.0], length)
    .base_data(low);
```

On a logarithmic value axis what must be positive is the end of a bar, its base plus its value. A bar whose base is not positive is drawn from the low edge of the plot area, a bar whose end is not positive is not drawn, and validation warns about each.

`bars(positions)` writes grouped and stacked bars into ordinary bar series, one per call of `series` or `stacked`, each with its own label, colour and legend entry. It returns a `BarsMut` that holds the positions:

- `series(label, values)` adds a column of its own.
- `stacked(column, label, values)` adds a part to the column of that name, created where it first appears. The parts of a column build on one another in the order they were added: positive values stack upwards from 0 and negative values downwards, separately, and a part whose value is not finite contributes nothing. The parts share the positions of the helper, so they are matched by index.
- `gap(g)` sets the space between neighbouring clusters as a fraction of the pitch, 0.45 by default, so that a lone series of the helper is as wide as one drawn by `bar`, and `group_gap(g)` the space between neighbouring columns of a cluster as a fraction of a column, 0 by default, at which the columns touch.
- `horizontal()` lays every series flat, and `margin(f)` sets the margin of every series.
- `ids()` returns the series in the order they were added, and `last()` and `get(index)` return the `BarMut` of a series, so that it can be styled like any other.

Every call rewrites the width, offset and base of every series the helper holds, so the result does not depend on the order of the calls: for `m` columns each series is the fraction `(1 − gap)(1 − group_gap) / m` of the pitch wide, and the series of column `k` are offset by `(k − (m − 1) / 2) / (1 − group_gap)` widths. A style set through `last()` or `get(index)` survives the later calls, which change only where the bars are placed. Three series compared across four categories:

```rust
let categories = [0.0, 1.0, 2.0, 3.0];
let mut ax = fig.axes(0, 0);
ax.bars(categories)
    .series("Model A", [3.0, 4.5, 2.0, 5.0])
    .series("Model B", [2.5, 3.0, 4.0, 4.5])
    .series("Model C", [4.0, 2.0, 3.5, 3.0]);
ax.xticks(categories)
    .xtick_labels(["Lift", "Drag", "Mass", "Cost"])
    .legend(LegendLocation::NorthWest);
```

Two stacks of gains and losses stand side by side, each a column of the cluster, and the losses of 2026 are drawn in a colour of their own:

```rust
let mut ax = fig.axes(0, 0);
let mut bars = ax.bars([0.0, 1.0, 2.0]);
bars.stacked("2025", "Gains 2025", [3.0, 2.0, 4.0])
    .stacked("2025", "Losses 2025", [-1.0, -2.5, -0.5])
    .stacked("2026", "Gains 2026", [3.5, 2.5, 3.0])
    .stacked("2026", "Losses 2026", [-1.5, -1.0, -2.0]);
bars.last().face_colour(Colour::rgb(0.8, 0.1, 0.1));
```

Because each series draws only its own bars, hiding one by its legend entry moves no other bar: a hidden column leaves its place empty, and a hidden part of a stack leaves a gap in its column.

`colours` gives each bar its own colour, such as one that highlights a bar among grey ones; it stores an indexed [colour scale](colour.md) of the distinct colours and, per bar, the index of its colour. `colour_data` colours the bars by a quantity through the colour scale of the axes instead, as it colours the markers of a series.

```rust
let grey = Colour::rgb(0.6, 0.6, 0.6);
let red = Colour::rgb(0.8, 0.1, 0.1);
fig.axes(0, 0)
    .bar([0.0, 1.0, 2.0, 3.0], [3.0, 1.0, 4.0, 2.0])
    .colours([grey, grey, red, grey]);   // the third bar stands out
```

A datatip in the [viewer](viewer.md#datatips) names the bar under the pointer with its position, value and base, the segment it spans from its base to its end, and the name of its category when the axis names it with a text tick label. The [figure schema](../reference/figure-schema.md#bar) states the rules of bars in full. The [grouped bar chart](../gallery/bar_chart.md) in the gallery compares three series across four categories, and [stacked, horizontal, floating and highlighted bars](../gallery/bar_variants.md) shows a stack with negative parts, bars lying flat beside long names, floating ranges and per-bar colours.

### Stairs

`stairs(edges, values)` draws a stepped outline that holds each value between two neighbouring edges, of which there is one more than values, as the outline of a histogram is drawn (matplotlib's `stairs`). `stairs_at(x, values, step)` holds each value at a sample instead (MATLAB's `stairs` and matplotlib's `step`), and `step` says where each step occurs: `StepAt::Post` holds a value from its sample up to the next, `StepAt::Pre` from the previous sample up to its own, and `StepAt::Mid` changes value midway between the samples. Both return a `StairsMut`.

The outline is open by default: it starts at the first value and ends at the last, in the next colour of the colour order. `base(b)` drops the outline to `b` at both ends, without drawing a line along the base, and `fill(colour)` then fills the area between the outline and the base. Stairs are a line that may shade an area, so their colours are set by `colour` and `fill`, whereas bars and cells, whose mark is a closed shape, have a face and an edge, as [ADR 0028](../adrs/0028-closed-shapes-have-faces-and-lines-have-fills.md) records. A value that is not finite breaks the outline, and each unbroken piece of a based outline drops to the base at both of its ends.

```rust
let edges = [0.0, 1.0, 2.0, 4.0, 5.0];
let counts = [3.0, 7.0, 4.0, 1.0];
let mut ax = fig.axes(0, 0);
ax.stairs(edges, counts)
    .label("Counts")
    .base(0.0)
    .fill(Colour::rgb(0.6, 0.75, 0.9))
    .fill_opacity(0.6)
    .colour(Colour::rgb(0.1, 0.3, 0.6))
    .line_width(1.25);
ax.stairs_at([0.0, 1.0, 2.0, 4.0], [1.0, 3.0, 2.0, 5.0], StepAt::Post)
    .label("Set point")
    .dash(Dash::Dashed);
```

`orientation(Orientation::Horizontal)` places the edges along y and the values along x, which draws a profile against height. A datatip on stairs names the two edges of the step under the pointer and the value it holds. The [stairs](../gallery/stairs.md) entry of the gallery draws both kinds: a sampled signal held between samples, and an octave-band spectrum held between the edges of its bands, based and filled.

### Cells and categorical rows

`cells(values)` draws a grid of rectangular cells, each coloured by its value through the default [colour scale](colour.md) of the axes, as MATLAB's `heatmap` and matplotlib's `pcolormesh` do. The values are a `Matrix`, or a `ByteMatrix` of whole numbers such as the indices of categories, of `ny` rows and `nx` columns, and cell `(j, i)` holds the value in row `j` and column `i`. Without explicit edges the cells are centred on whole numbers, so that cell `(j, i)` is centred on `(i, j)`; `column_edges(edges)` and `row_edges(edges)` place them between edges of any spacing instead, one more than the columns or rows, which is how a [two-dimensional histogram](#histograms) of unequal bins is drawn. The cells are seamless and have no outline by default. `gap(x, y)` leaves the given fractions of the width and the height of each cell empty, measured on the page, and `edge_colour` and `edge_width` outline every cell; an automatic or colourmapped outline takes the colour of its cell. The automatic limits end exactly at the outer edges of the cells. `cells` returns a `CellsMut`. Cells are an artist of their own rather than a form of scalar image or surface, because their values belong to the cells rather than to the nodes between them, and their edges may be uneven, lie along a logarithmic axis and be set apart by gaps, as [ADR 0027](../adrs/0027-cells-are-an-artist-of-their-own.md) records.

```rust
let counts = Matrix::from_rows(&[[1.0, 4.0, 2.0], [3.0, 9.0, 5.0]]);
fig.axes(0, 0)
    .cells(&counts)
    .column_edges([0.0, 1.0, 3.0, 7.0])
    .row_edges([0.0, 0.5, 2.0])
    .edge_colour(Colour::WHITE)
    .label("Counts");
```

A categorical axis places its categories at 0, 1, …, N − 1 and names them with text tick labels, which is where cells on unit edges lie. `xcategories(names)` writes those ticks and labels on the x axis, and `ycategories(names)` writes them on the y axis and reverses it, so that the first category is at the top, as the rows of a table are read. `ycategory_groups(groups)` lays the rows out in groups: from the top, each group takes a header row named by the group in bold, then one row per member, and one blank row without a tick separates consecutive groups. It returns a `CategoryRows`, whose `row(group, member)` and `header(group)` give where each row lies and whose `len()` counts the rows, header and blank rows included. The names are LaTeX source, like every other text of the figure, so a header is written `\textbf{group}` around the name as given, and a character that LaTeX reserves must be escaped by the caller.

`occupancy(rows)` draws a matrix whose rows may be of different lengths, such as the branches of each subroutine of a program, each coloured by its status. It pads every row with NaN at its end to the length of the longest, which the default out-of-range policy draws as nothing, so that a short row ends where its data ends; it places the cells on unit edges with a gap of 0.2 along both axes, and hides the x axis, because the position of a cell within its row names nothing. Together with `ycategory_groups`, `CategoryRows::place` arranges the data of each member, given in the order the members were laid out, in that member's row, leaving every header and blank row empty, so that each row of cells lies beside its own name:

```rust
let mut fig = Figure::new().tiles(2, 1).fit_row(1);
let status = fig
    .categorical_scale([
        (Colour::rgb(0.0, 0.6, 0.3), "taken"),
        (Colour::rgb(0.8, 0.2, 0.1), "not taken"),
        (Colour::rgb(0.6, 0.6, 0.6), "not reachable"),
    ])
    .id();
let mut ax = fig.axes(0, 0);
let rows = ax.ycategory_groups([
    ("xpanel.f", vec![r"\texttt{psilin}", r"\texttt{ggcalc}"]),
    ("xbl.f", vec![r"\texttt{blsolv}"]),
]);
let branches = [vec![0.0, 1.0, 0.0, 2.0], vec![1.0, 1.0], vec![0.0, 0.0, 0.0]];
ax.occupancy(rows.place(&branches))
    .colour_scale(status)
    .label("Branches");
fig.panel(1, 0).legend().item(status); // a key of the statuses under the plot
```

A datatip in the [viewer](viewer.md#datatips) names the cell under the pointer by its row and column in the array, its value in the words of its scale (the label of its category, through a categorical scale), and the names of its row and column when the axes name them with text tick labels. A cell that its scale leaves transparent, such as the padding of a short row, has no datatip, and neither has the gap between cells. The [figure schema](../reference/figure-schema.md#cells) states the rules of cells in full. The gallery shows both figures of a coverage study: the [branch coverage occupancy matrix](../gallery/branch_coverage.md), with grouped rows and a key of statuses under the plot, and the [case by subroutine coverage matrix](../gallery/coverage_matrix.md), with turned column names, a discrete colourbar with a key for the cells not entered, and a dot overlay.

### Histograms

`hist(sample)` bins a sample and draws each bin as a bar that spans the bin and rises from 0 to the number of samples in it, so that neighbouring bars touch, in the next colour of the axes colour order (MATLAB's `histogram`, Matplotlib's `hist`). It returns a `HistMut`. The binning follows `numpy.histogram`: the bins span the range of the finite samples, every bin is half open except the last, which is closed so that the largest sample is counted, and samples that are NaN or infinite are left out.

The figure stores the binned values, not the sample. With the bars it stores a record of how they were binned: the bins and the range as the program gave them, the edges they resolved to, the normalisation, the number of samples counted and the numbers left out, as [ADR 0029](../adrs/0029-histograms-store-their-bins-and-how-they-were-made.md) decides. A [datatip](viewer.md#datatips) therefore reports the count and the density of the bin under the pointer whatever the normalisation, but the viewer cannot rebin the histogram, because the sample is not in the figure; different bins are made by changing the program. A sample given as the identifier of a data array of the figure is read and not referenced, so the array stays as its author made it, and [validation](#validating-a-figure) reports it as unused data while no other plot refers to it.

`bins(spec)` sets how the range is divided:

- `Bins::Count(n)` gives `n` bins of equal width.
- `Bins::Width(w)` gives bins of width `w` from the minimum of the range, the last of which may extend beyond the largest sample.
- `Bins::Edges(edges)` gives the bins between the edges, which may differ in width; samples outside the first and last edges are left out.
- `Bins::Rule(rule)` lets a rule choose a number of equal bins from the sample: `BinRule::Auto` (numpy's `'auto'`, the default), `Sturges`, `Scott`, `FreedmanDiaconis`, `Sqrt`, or `Integers`, which gives one bin of unit width centred on each whole number, for samples of counts.

`range(min, max)` bins that range instead of the range of the sample, and leaves out the samples outside it. `weights(data)` counts each sample as its weight, so that a bin holds the sum of the weights of its samples. `normalise(norm)` chooses what the height of a bar means, with MATLAB's names: `HistNorm::Count` (the default), `Probability` (the count divided by the number of samples counted), `Percentage`, `CountDensity` (the count divided by the width of the bin), `Density` (the probability divided by the width of the bin, so that the bars enclose unit area, as a probability density function laid over them does), `CumulativeCount` and `Cdf` (the cumulative probability, which ends at 1). The samples left out by a range or because they are not finite are left out of the total too, as numpy leaves them out.

`style(style)` chooses how the bins are drawn: `HistStyle::Bar` (the default), `HistStyle::Step`, the outline of the bins as [stairs](#stairs) closed down to 0 at both ends, which is how several samples are overlaid without hiding one another, or `HistStyle::FilledStep`, the same outline filled in its own colour. `colour(c)` sets the colour of the bars or of the outline and its fill, `label(text)` names the histogram in a legend, and `orientation(Orientation::Horizontal)` lays the bins along y, as a marginal histogram beside the y axis of a scatter plot lies.

```rust
let mut ax = fig.axes(0, 0);
for (sample, name) in [(&before, "Before"), (&after, "After")] {
    ax.hist(sample)
        .bins(Bins::Edges(edges.clone()))     // the same bins, so that the outlines compare
        .normalise(HistNorm::Density)
        .style(HistStyle::Step)
        .label(name);
}
ax.plot(&x, &pdf).label("Normal PDF");        // a density laid over the outlines
```

Each setter that changes the binning bins the sample again and replaces what the figure stores, and changing the style replaces the bars by stairs, or the reverse, in the same place among the plots of the axes and with the same identifier, label and colour. The setters may therefore be called in any order. The handle keeps a copy of the sample while it lives, and `summary()` returns the number of samples counted and the numbers left out for each reason. A specification that cannot be applied, such as zero bins, a width that is not positive, a reversed range or weights of the wrong length, does not stop the program: the histogram draws nothing and stores no record, [validation](#validating-a-figure) warns that it has nothing to draw, and `error()` returns the reason until a later setter corrects it. An empty sample, or one whose every value is NaN, is not a mistake: it draws nothing and records that nothing was counted.

`hist_counts(edges, counts)` draws counts binned elsewhere, by MATLAB's `histcounts`, numpy or an instrument, as the touching bars that `hist` would draw, one fewer than the edges. It returns the `BarMut` of ordinary bars, which carry no record, because the figure cannot know how many samples the counts hold or how they were binned; `stairs(edges, counts)` draws the same counts as an outline.

`hists(bins)` draws several samples as stacked or grouped histograms, the counterpart of [`bars`](#bar-charts), and returns a `HistsMut`. `series(label, sample)` adds a histogram as a column of its own, and `stacked(column, label, sample)` adds one to the stacked column of that name. Every sample is binned on one shared set of edges, so that the samples compare bin by bin: explicit edges are used as given, and any other specification is applied to all the samples pooled together. The histograms are placed by the same code that places the series of `bars`: grouped histograms split each bin into equal parts in the order they were added, the first at the low end, and each stacked histogram spans its bin and rests on those added to its column before it. `normalise(norm)` and `range(min, max)` apply to every histogram, and how each is normalised depends on how it is placed, as [normalising stacked and side-by-side histograms](#normalising-stacked-and-side-by-side-histograms) describes. `horizontal()` lays every histogram flat, with the bins along y. `ids()`, `last()` and `get(index)` return the histograms for styling, and `error()` returns the reason when the specification cannot be applied. A datatip on a member of a grouped histogram reports the count and density of the whole bin, although the member draws only its share of it.

```rust
fig.axes(0, 0)
    .hists(Bins::Count(20))
    .stacked("all", "Control", &control)
    .stacked("all", "Treated", &treated);
```

`hist2d(x, y)` bins pairs of samples along x and y and draws each bin as a [cell](#cells-and-categorical-rows) between its edges, seamless, coloured by its count through the default [colour scale](colour.md) of the axes (MATLAB's `histogram2` viewed from above, Matplotlib's `hist2d`). It returns a `Hist2dMut`, whose `bins(x, y)`, `range(x, y)`, `weights` and `normalise` apply along both dimensions as those of `hist` apply to one, a density being divided by the area of its bin. `min_count(c)` makes every bin with fewer than `c` samples NaN, so that it draws nothing and the background shows through, as Matplotlib's `cmin` does; this also keeps empty bins off a logarithmic colour scale, which cannot place a count of 0. `gap(x, y)`, `colour_scale(id)` and `label(text)` set the properties of the cells. The cells store their own record of how they were binned, so a datatip on a cell reports its count and density as one on a bar does.

```rust
let mut fig = Figure::new().tiles(1, 3).fit_col(1);
let mut ax = fig.axes(0, 0);
ax.hist2d(&x, &y)
    .bins(Bins::Count(40), Bins::Count(40))
    .min_count(1.0);                           // empty bins draw nothing
let counts = ax.colour_scale().norm(ColourScaleNorm::Log).title("Count").id();
fig.panel(0, 1).colourbar(counts);              // the colourbar in its own column
fig.axes(0, 2)
    .density_contour(&x, &y)
    .bins(Bins::Count(25), Bins::Count(25))
    .normalise(HistNorm::Density)
    .levels(8)
    .filled(true);
```

`density_contour(x, y)` bins pairs as `hist2d` does and draws the [contours](#contours) of the binned values on the grid of the bin centres (Plotly's `histogram2dcontour`). It returns a `DensityContourMut`, whose binning setters are those of `Hist2dMut`, and whose `levels(n)`, `level_values(levels)`, `filled(true)` and `colour_scale(id)` set the contour as `contour` and `contourf` do. A contour stores no record of its binning, because its field is sampled at the bin centres rather than held in bins.

The gallery's [histograms](../gallery/histogram.md) overlay two samples as step outlines of their densities with fitted normal densities, and stack the same samples as counts; its [two-dimensional histogram and density contour](../gallery/histogram_2d.md) draws a correlated sample as cells on a logarithmic colour scale and as filled contours of its density. A histogram of angles, which wraps round a turn, is drawn by [`polar_hist`](#polar-histograms-and-wind-roses) in a polar axes.

#### Normalising stacked and side-by-side histograms

The histograms of a stacked column are normalised together, by the pooled total of every sample in the column, as Matplotlib's `hist(stacked=True, density=True)` and seaborn's `histplot(multiple="stack")` with its default `common_norm=True` normalise them. The top of the stack is therefore the normalised histogram of the pooled sample, and each layer is its member's share of it: a stack of densities encloses unit area, a stack of probabilities sums to 1, a stack of percentages sums to 100, and a cumulative stack ends at the pooled total, or at 1 for a CDF. Counts and count densities are not divided by a total, so they are the same however the histograms are normalised.

Histograms that stand side by side, each in a column of its own, are normalised each by its own total, because they are placed side by side to compare their shapes: each density histogram encloses unit area, whatever the size of its sample.

`common_norm(true)` normalises every histogram of the helper by the pooled total of all its samples, whether they are stacked or side by side, so that side-by-side histograms show how the pooled sample divides among them. `common_norm(false)` normalises every histogram by its own total, so that each layer of a stack is a distribution of its own and the stack shows the sum of their shapes. The setter gives the same result whether it is called before or after the histograms are added.

```rust
// The outline of the stack is the density of the pooled sample.
fig.axes(0, 0)
    .hists(Bins::Count(20))
    .normalise(HistNorm::Density)
    .stacked("all", "Control", &control)
    .stacked("all", "Treated", &treated);

// Each layer encloses unit area of its own, so the stack encloses an area of 2.
fig.axes(0, 1)
    .hists(Bins::Count(20))
    .normalise(HistNorm::Density)
    .common_norm(false)
    .stacked("all", "Control", &control)
    .stacked("all", "Treated", &treated);
```

Each histogram keeps a record of the total its values were normalised by, which for a histogram normalised with others is their pooled total, and of the samples its own sample lost because they were not finite or lay outside the range. From that record, a datatip on a layer of a stack reports the count of the member's own samples in the bin, and as its density the member's contribution to the density of the stack, so that the densities of the layers of a bin add up to the density of the stack there.

### Contours

`contour(x, y, z)` draws isolines of the field `z`, `contourf(x, y, z)` fills the bands between levels, and `contour3(x, y, z)` draws each isoline at the height of its level in a three-dimensional axes. Each isoline and band is coloured by its level through the [colour scale](colour.md) of the axes. A contour without levels of its own takes them from its scale: ten levels at round values through a continuous scale, and the band edges of a discrete scale, as [discrete scales and filled contours](colour.md#discrete-scales-and-filled-contours) shows.

```rust
let mut ax = fig.axes(0, 0);
ax.contourf(&x, &y, &z).levels(12);                        // about 12 levels at round values
ax.contour(&x, &y, &z).level_values([-1.0, 0.0, 1.0]).colour(Colour::BLACK);
```

The coordinates `x` and `y` of any gridded plot are either vectors, which describe a rectilinear grid with one coordinate per column or row, or matrices of the same shape as `z`, which describe a curvilinear grid with coordinates for every node.

### Vector fields

`quiver(x, y, u, v)` draws an arrow with components `(u[i], v[i])` at each point `(x[i], y[i])`, and `quiver3(x, y, z, u, v, w)` does so in three dimensions. Arrows are scaled automatically so that they do not overlap.

```rust
let (xx, yy) = meshgrid(&x, &y);
fig.axes(0, 0)
    .quiver(xx.values(), yy.values(), u.values(), v.values())
    .scale(0.8)          // multiply the automatic scale; or .no_scale() to use lengths in data units
    .head_size(0.3)      // head length as a fraction of arrow length
    .line_width(0.5)
    .colour(Colour::BLACK);
```

### Surfaces

`surf(x, y, z)` draws the surface of the heights `z` over a grid, whose faces are coloured by height through the [colour scale](colour.md) of the axes and outlined by thin black edges. `mesh(x, y, z)` draws a wireframe whose faces are filled with the background colour, so that they hide the edges behind them, and whose edges are coloured through the colour scale. Both convert the axes to three dimensions.

```rust
fig.axes3(0, 0)
    .surf(&x, &y, &z)
    .edge_colour(None)                   // hide the edges
    .face_colour(ColourSpec::Colourmapped) // the default for surf
    .edge_width(0.25)
    .colour_data(&c);                    // colour by another matrix instead of by height
```

Wherever a colour is set, a `Colour` gives a fixed colour, `None` hides the part whose colour it is, and a `ColourSpec` chooses the automatic colour (`ColourSpec::Auto`) or a colour mapped through the artist's colour scale (`ColourSpec::Colourmapped`). On the faces and edges of a surface and the isolines of a contour, which have no colour of their own, the automatic colour is the mapped colour. A hidden line, edge, face or fill keeps its colour, width, dash pattern and opacity, and giving it a colour shows it again; `dash(None)` and `edge_dash(None)` hide a line in the same way, and a dash pattern shows it. The one exception is the line of a series: `colour` never shows a hidden line, so that the markers of a scatter can be coloured without joining them, and `dash(Dash::Solid)` shows it.

A surface of ten thousand faces or more is exported as an image rather than as one path per face; see [dense surfaces](#dense-surfaces).

#### Surfaces in two-dimensional axes

`surface(x, y, z)` draws the same surface as `surf`, with the same defaults, and leaves the axes as it is: a two-dimensional axes stays two-dimensional, and a three-dimensional axes keeps its view. A two-dimensional axes shows a surface from directly above, which makes it a pseudocolour plot: the equivalent of MATLAB's `pcolor`, of matplotlib's `pcolormesh` and `pcolor`, and of Plotly's `Heatmap`. The grid alone places the faces. The field `z` positions nothing, and colours the faces unless `colour_data` is given.

```rust
let radius = logspace(0.0, 0.6, 17);                  // rings from r = 1 to r ≈ 4, crowded towards r = 1
let angle = linspace(0.0, std::f64::consts::TAU, 73); // the first and last spokes coincide
let (theta, r) = meshgrid(&angle, &radius);           // the angle and the radius of every node
let x = Matrix::from_fn(r.rows(), r.cols(), |row, col| r[(row, col)] * theta[(row, col)].cos());
let y = Matrix::from_fn(r.rows(), r.cols(), |row, col| r[(row, col)] * theta[(row, col)].sin());
let field = Matrix::from_fn(r.rows(), r.cols(), |row, col| r[(row, col)].ln() * theta[(row, col)].sin());

let mut ax = fig.axes(0, 0);
ax.surface(x, y, &field)   // coordinate matrices make a curvilinear grid
    .edge_colour(None);     // no edges, as MATLAB's `shading flat`
ax.colour_scale().colourmap(Colourmap::Viridis);
```

Out of the box, a surface in a two-dimensional axes and a [scalar image](#images) differ in one respect only: the values of an image are pixels, and the values of a surface are vertices.

| | `scalar_image` | `surface` in a two-dimensional axes |
| --- | --- | --- |
| A value belongs to | the centre of a pixel | a vertex of the grid |
| A field of n rows and m columns draws | n × m pixels, each in the colour of its own value | (n − 1) × (m − 1) faces, each in the colour of the mean of its four corner values |
| Placement | evenly spaced pixel centres, given by the first and last centre along each axis | any rectilinear grid (two coordinate vectors) or curvilinear grid (two coordinate matrices) |
| Logarithmic axes | drawn with each pixel between its pixel edges mapped through the axis, so pixels of equal pitch in the data are of unequal widths on the page | drawn, because every vertex is placed through the scale of its axis |
| Drawn as | one flat raster at its own resolution | one quadrilateral per face, with optional edges |

An image therefore suits evenly sampled data such as a camera frame, a matrix or the bins of a Fourier transform, and a surface suits data on an uneven, polar or otherwise mapped mesh, including data sampled at points spaced evenly in their logarithm. Because a field of n rows draws n − 1 rows of faces, a field with a single row or a single column has no face: the figure is valid, the surface is not drawn, validation warns of it with a `NothingToDraw` warning that names the surface, and the [report](#exporting-pdf) that `export_pdf` returns names it too. MATLAB's `pcolor` differs in one detail: with its default shading it gives each face the value of its first corner, so the last row and column of the field are never shown, whereas IronLAB gives each face the mean of its four corners, so every value contributes.

A surface added with `surface` is an ordinary surface, so a later `surf` or `mesh` in the same axes converts that axes to three dimensions and the earlier surface is drawn there with `z` as its height. The [Flow past a cylinder](../gallery/cylinder_flow.md) gallery entry draws a field on a polar mesh in this way, and the [figure schema](../reference/figure-schema.md#surface) states how a surface is stored.

### Images

An image is a raster of pixels, each with one flat colour, placed by the coordinates of its pixel centres. Two functions draw the two kinds of image, which differ in where the colour of a pixel comes from.

- `image(&pixels)` draws a true-colour image (MATLAB's `image` with a true-colour array). Its argument is a `Pixels`: the red, green and blue components of every pixel, with an optional alpha component, one byte each. Pixels are built from the bytes of a decoded image with `Pixels::from_rgb8` or `Pixels::from_rgba8`, from a function of the row and column with `Pixels::rgb_from_fn` or `Pixels::rgba_from_fn`, or from one `Matrix` per component with `Pixels::from_planes`, to which `with_alpha` attaches a plane of opacities.
- `scalar_image(&values)` draws a scalar image, whose pixels each hold one number, mapped to a colour through a [colour scale](colour.md) exactly as the colour data of a surface is. Through the default scale of the axes, a continuous scale, it is MATLAB's `imagesc`. Through an indexed scale, each whole number names an entry of a palette, as MATLAB's `image` with an indexed array does; [indexed and categorical scales](colour.md#indexed-and-categorical-scales) shows how.

The values of a scalar image come from a `Matrix`, stored as floating-point values, or from a `ByteMatrix`, its 8-bit counterpart, which stores bytes exactly and at a quarter of the size.

```rust
let x = linspace(-2.0, 2.0, 81);
let y = linspace(-1.0, 1.0, 41);
let field = Matrix::from_fn(y.len(), x.len(), |row, col| (x[col] * y[row]).sin());
let classes = ByteMatrix::from_fn(y.len(), x.len(), |row, col| ((row + col) % 4 * 85) as u8);
let pixels = Pixels::rgb_from_fn(64, 64, |row, col| Colour::rgb(row as f32 / 63.0, col as f32 / 63.0, 0.5));

let mut fig = Figure::new().tiles(1, 3);
let mut ax = fig.axes(0, 0);
ax.scalar_image(&field)
    .pixel_columns(-2.0, 2.0)  // the centres of the first and last columns
    .pixel_rows(-1.0, 1.0)     // the centres of the first and last rows
    .label(r"$\sin xy$");
ax.colour_scale()               // the scale the image created as the default of its axes
    .colourmap(Colourmap::Magma)
    .limits(-1.0, 1.0)
    .non_finite(Colour::BLACK); // a NaN is drawn in black instead of being left transparent
let palette = fig.indexed_scale(Colourmap::Viridis.sample(256)).id();
fig.axes(0, 1)
    .scalar_image(&classes)    // each byte names an entry of the 256-colour palette
    .colour_scale(palette)
    .pixel_columns(-2.0, 2.0)
    .pixel_rows(-1.0, 1.0);
fig.axes(0, 2).image(&pixels).pixel_columns(0.0, 1.0).pixel_rows(1.0, 0.0); // rows count down from the top
```

An image is placed by the centres of its first and last pixels along each axis of its plane: `pixel_columns(first, last)` places its columns and `pixel_rows(first, last)` its rows. The pitch between centres follows from the number of pixels, and the image extends half a pitch beyond each centre, so the scalar image above, with 81 columns centred from −2 to 2, has a pitch of 0.05 and covers −2.025 to 2.025. Without a range the centres lie at 0, 1, …, n − 1, so an image of n columns covers −0.5 to n − 0.5. Row 0 of the array always lies at the first row centre and column 0 at the first column centre, so a range whose `last` is less than its `first` mirrors the image along that axis, as the row range of the `image` call above does. [Image orientation](#image-orientation) shows how the two ranges turn, stretch and shift an image. The x and y limits of an axes that holds only images are the exact edges of their pixels, as they are for the grid of a contour or surface.

What a pixel draws when its value lies outside the range of its colour scale, names no entry of a palette, or is not finite, is decided by the scale rather than by the image, so that every artist that names the scale treats such values alike. [Values out of range](colour.md#values-out-of-range) describes the policies.

A colour scale is shown to the reader by a colourbar, in a panel beside the plots or inside the plot area, as [showing a scale with a colourbar](colour.md#showing-a-scale-with-a-colourbar) describes. In a figure made with `Figure::new().tiles(1, 2).fit_col(1)`, for example, `fig.panel(0, 1).colourbar(scale)` shows the scale with the identifier `scale` beside the plot in the first column.

In a three-dimensional axes an image lies in one of the three coordinate planes, chosen with `plane`. `ImagePlane::Xy { z }` is the floor, `ImagePlane::Xz { y }` and `ImagePlane::Yz { x }` are the walls, and the offset is the coordinate of the plane along the third axis, or `None` for the low end of that axis, so `plane(ImagePlane::Xz { y: Some(0.0) })` stands the image on the wall at y = 0. The columns of the image run along the first axis of its plane and the rows along the second. Placing an image on a wall converts a two-dimensional axes to three dimensions, as `surf` does, whereas the xy plane leaves the axes as it is, because it is the only plane a two-dimensional axes can show. An image on a face of the axes box, as an image without an offset is, is painted behind everything else in the axes when its face is at the back of the current view and in front of everything else when it is at the front; an image at an interior offset is sorted among the faces, lines and markers by its depth.

#### Images on logarithmic axes

An image whose plane has a logarithmic axis is drawn with every pixel between its own pixel edges mapped through that axis. The pixels keep an equal pitch in the data, as the placement defines them, so on the page they are of unequal widths: along a logarithmic axis a pixel near the low end of a decade is wider than one of the same pitch near its high end. This is what a spectrogram computed with a Fourier transform needs, because the transform resolves frequency in bins of equal width, and those bins are what the reader should see against a logarithmic frequency axis.

A logarithmic axis has no place for zero or a negative coordinate, so the first and last pixel edges along a logarithmic axis of the image's plane must both be positive. The default placement centres the pixels on 0, 1, …, n − 1, which puts the first edge at −0.5, so an image on a logarithmic axis is placed with `pixel_columns` or `pixel_rows`. An image whose edge along such an axis is not positive is an `InvalidImagePlacement` error, whose message names the image, the axis and the edge. Only the two axes of the image's plane count. The third axis of a three-dimensional axes, along which the plane is only offset, may be logarithmic, provided that an explicit offset along it is positive; a plane offset to zero or to a negative coordinate along a logarithmic third axis has no position and is also an `InvalidImagePlacement` error. The z axis of a two-dimensional axes is never drawn, so its scale does not matter.

```rust
let bin_hz = 48_000.0 / 1024.0;                    // the width of one bin of the transform
// `stft` stands for the power of the 511 bins above the mean in each of 120 frames.
let power = Matrix::from_fn(511, 120, |row, col| stft(col, row + 1));

let mut ax = fig.axes(0, 0);
ax.scalar_image(&power)
    .pixel_columns(0.5 / 15.0, 8.0 - 0.5 / 15.0)   // the centres of the frames, in seconds
    .pixel_rows(bin_hz, 511.0 * bin_hz);           // bins 1 to 511, whose edges are all positive
ax.yscale(Scale::Log);
```

The [Image on a logarithmic frequency axis](../gallery/fft_spectrogram.md) gallery entry draws such a spectrogram. On screen and in a PNG the image is drawn as a warped raster. A PDF has no warped raster, so an exported image on a logarithmic axis is written as one filled path per pixel, which keeps every pixel edge exact; an image with as many pixels as the [raster threshold](#dense-surfaces) of the export is embedded as a raster instead, and the export report says so with a `RasterisedForWarp` warning that gives the number of pixels.

Values that belong to the nodes of a grid rather than to pixels, such as the output of a constant-Q analysis sampled at frequencies spaced evenly in their logarithm, are drawn as a [surface](#surfaces-in-two-dimensional-axes) instead. A surface is made of vertices, each of which is placed through the scale of its axis, so its faces stretch and shrink with the logarithmic axis exactly as the data does, and the values become the field of a surface whose grid holds the coordinates of the samples:

```rust
let time = linspace(0.0, 8.0, 241);                            // the times of the samples
let frequency = logspace(20f64.log10(), 20e3f64.log10(), 241); // the frequencies of the samples
// `psd` stands for whatever computes the power spectral density at one time and frequency.
let power = Matrix::from_fn(frequency.len(), time.len(), |row, col| psd(time[col], frequency[row]));

let mut ax = fig.axes(0, 0);
ax.surface(&time, &frequency, &power).edge_colour(None);
ax.yscale(Scale::Log);
```

The values of a surface belong to its vertices, so a grid of n rows and m columns draws (n − 1) × (m − 1) faces, each in the colour of the mean of its four corners, as the [comparison above](#surfaces-in-two-dimensional-axes) describes. A face that touches a vertex at a coordinate that is not positive on a logarithmic axis is left out, and validation warns of it with `NonPositiveOnLogAxis`. In a three-dimensional axes the same values are drawn on the floor by a surface whose field `z` holds the height of the floor at every node and whose colour data, given with `colour_data`, holds the values; on a wall, a curvilinear grid holds the wall's constant coordinate in one of its coordinate matrices. The [Spectrogram on a logarithmic frequency axis](../gallery/sweep_spectrogram.md) gallery entry draws a spectrogram in this way.

An exported PDF embeds every image on linear axes at its own resolution, without resampling, so a PDF grows with the number of pixels rather than with the size of the figure. A `.fig` file stores the bytes of a `Pixels` or a `ByteMatrix` as one byte each, whereas JSON writes one number per component as text, so a large image is saved as `.fig`.

In the viewer, resting the pointer over an image in a two-dimensional axes reads the pixel beneath it, as described in [datatips](viewer.md#datatips). The gallery entries [Image](../gallery/image.md), [Mapped image](../gallery/mapped_image.md) and [Indexed image](../gallery/indexed_image.md) show a true-colour image and a scalar image through a continuous and through an indexed scale, [Image orientation](../gallery/image_orientation.md) shows one photograph with three placements, [Mapped image and surface](../gallery/mapped_image_and_surface.md) shows an image on the floor of a three-dimensional axes beneath a surface that covers it, and [Correlation peak in 3D](../gallery/correlation_peak.md) shows images in each of the three coordinate planes at explicit offsets, on a face of the box and inside it. The decisions behind the image artists are recorded in [ADR 0011](../adrs/0011-image-artists.md), and the replacement of its colour-indexed and colour-mapped kinds by the scalar image in [ADR 0024](../adrs/0024-colour-scales-colourbars-and-colour-keys.md).

#### Image orientation

Row 0 of the array lies at the first row centre, and the default placement puts that centre at y = 0, at the bottom of an axes whose y coordinate increases upwards. Row 0 of a decoded photograph is its top row, and row 0 of a matrix is the row that is printed first, so with the default placement a photograph appears upside down and a matrix appears with its first row at the bottom. The row range turns the image the right way up, and the same two ranges express every other axis-aligned transform. The three recipes below draw the same 256 × 256 `pixels`.

```rust
// Default placement: the pixel in row r and column c is centred on (c, r), so row 0 lies at the bottom.
ax.image(&pixels);

// Flip in y: the default row centres written from the last to the first. Row 0 lies at the top, and the image
// covers the same region as before. For n rows the range runs from n − 1 to 0.
ax.image(&pixels).pixel_rows(255.0, 0.0);

// Flip, stretch and shift in both directions. Both ranges descend, so the image is upright and mirrored in x. The
// column pitch is (50 − 458) / 255 = −1.6 and the row pitch is (200 − 404) / 255 = −0.8, so the image is 1.6 times
// as wide and 0.8 times as high as before. The first and last centres say where it lies.
ax.image(&pixels)
    .pixel_columns(458.0, 50.0)
    .pixel_rows(404.0, 200.0);
```

The second recipe gives an image of n rows the matrix orientation that MATLAB's `axis ij` and matplotlib's `origin="upper"` give: row 0 is at the top, and the rows count downwards. In IronLAB the y axis still increases upwards, so the pixel in row r is centred on y = n − 1 − r, and a line or marker drawn over the image uses that coordinate. A range in the units of the data, such as `pixel_rows(y_max, y_min)` for an image whose top row was sampled at `y_max`, serves the same purpose as matplotlib's `extent` and MATLAB's `XData` and `YData`, with the difference that the range names the centres of the outermost pixels rather than their outer edges.

!!! note "Why IronLAB has no axis-direction or image-origin property"

    IronLAB deliberately has no property that reverses an axis for an image or that moves the origin of an image to its top, such as MATLAB's `axis ij` or matplotlib's `origin`. Such a property applies a transform that is not written where the data is placed, and a reader of the plotting code must know the state of the axes to tell which way up the data lies. Out of the box, the only difference between an image and a [surface in a two-dimensional axes](#surfaces-in-two-dimensional-axes) is that an image holds pixels and a surface holds vertices, as the comparison table in that section sets out. Both follow the same convention: the first row and the first column lie at the first coordinate given, and the y coordinate increases upwards. From that consistent representation, every flip, stretch and shift is written explicitly in the placement of the image, which makes it easier to understand what happens to the data. The benefit is greatest when the data is volumetric and images and surfaces share an axes, because every artist in that axes is then placed in the same coordinates by the same rule.

The [Image orientation](../gallery/image_orientation.md) gallery entry draws the three recipes side by side in axes with the same limits, and the [figure schema](../reference/figure-schema.md#image-placement) states how a placement is stored.

### Alpha and opacity

Surfaces, images and contours can be drawn partly transparent. **Alpha** has the shape of the data: an array that gives every node of a surface, or every pixel of an image, its own transparency, so that it varies over the artist. **Opacity** is one number from 0 (transparent) to 1 (opaque, the default) for the whole artist. What is drawn is their product: a pixel whose alpha is 0.6 in an image whose opacity is 0.5 is drawn with an alpha of 0.3.

Use alpha when the transparency is part of the data, such as a mask or the confidence of each measurement, and opacity when the whole artist should be fainter, for example so that what lies beneath it shows through. An opacity can be changed in the [property editor](viewer.md#changing-a-property) of the viewer without regenerating any data, and it is the compact way to make an artist uniformly translucent: an RGB image with an opacity of 0.5 says the same as an RGBA image whose alpha is 0.5 everywhere, in three quarters of the bytes. The reasons for the two properties, and for controlling the faces and edges of a surface independently, are recorded in [ADR 0021](../adrs/0021-images-refused-on-logarithmic-axes-and-alpha-and-opacity.md).

```rust
let mut fig = Figure::new().tiles(1, 2);

// A scalar image whose pixels fade with the confidence of each measurement. A NaN confidence makes its pixel
// transparent, and a `ByteMatrix` of alpha from 0 to 255 is read as fractions of 255.
fig.axes(0, 0)
    .scalar_image(&speed)
    .alpha(&confidence)
    .opacity(0.9);

// A surface whose faces take their alpha from the confidence and are translucent throughout, so that the contours
// beneath them show through, and whose mesh lines are fainter still.
let mut ax = fig.axes3(0, 1);
ax.contour(&x, &y, &speed);
ax.surf(&x, &y, &speed)
    .face_alpha(&confidence) // one alpha per node: a face takes the mean of its corners
    .face_opacity(0.8)
    .edge_opacity(0.25);     // `edge_alpha` gives the edges an alpha of their own
```

`alpha` is available on `scalar_image`, whose pixels are a single value each; a true-colour `image` carries its alpha in its pixels, built with `Pixels::from_rgba8`, `Pixels::rgba_from_fn` or `with_alpha`, and takes an `opacity` like a scalar image. A surface has `face_alpha` and `edge_alpha`, one value per node of its field, and `face_opacity` and `edge_opacity`, so that its faces and the mesh of edges that borders them are controlled independently. A contour has `line_opacity` for its isolines and `fill_opacity` for its filled bands, and no alpha array, because each isoline and band is drawn in a single colour. An alpha value outside 0 to 1 is clamped, a NaN makes its pixel or face transparent, and the alpha of an image also applies to a pixel drawn in the fixed colour of an [out-of-range policy](colour.md#values-out-of-range). An opacity outside 0 to 1 is reported by [validation](#validating-a-figure) as `InvalidOpacity`.

In a three-dimensional axes a translucent face or image never hides what lies behind it, wherever it comes in the order in which the axes sorts its artists; [three-dimensional axes in PDF](#three-dimensional-axes-in-pdf) explains when such an axes is written to a PDF as an image. The legend sample of a translucent artist takes its opacity. The [Measured speed faded by its confidence](../gallery/piv_confidence.md) gallery entry draws both examples above, and the [figure schema](../reference/figure-schema.md#alpha-and-opacity) states exactly how the two combine.

## Sharing data between plots

A figure holds the values that its plots draw as **data arrays**, and each plot refers to its arrays by identifier rather than containing them. Values passed to a plotting function, such as a `Vec<f64>`, a slice or a `Matrix`, are copied into a new data array that has no name. Each plot therefore owns its own copy, and the program may change or drop its values after the call without affecting the figure. A record whose channels are all sampled at the same times would, however, store its time base once for every channel it plots.

`fig.data(name, values)` adds a data array with a name to the figure and returns a `DataArrayMut` handle, whose `id()` method returns the identifier of the array and whose `name(..)` method renames it. Every data argument of a plotting function accepts that identifier in place of values. A plot given an identifier refers to the existing array instead of copying it, so the array is stored once however many plots draw it, in any axes and in any role:

```rust
let t = linspace(0.0, 10.0, 10_001);
let mut fig = Figure::new().tiles(2, 1);
let time = fig.data("time (s)", &t).id();
fig.axes(0, 0).plot(time, &pressure);    // the time base is shared, and the pressure copied
fig.axes(1, 0).plot(time, &temperature);
```

Identifiers and values can be mixed argument by argument, as in this example, where the time base is shared and each channel is copied. The handle of a series also returns the identifiers of the arrays it refers to, through `x_data()` and `y_data()`, so that the arrays of one plot can be given to another without first being made with `fig.data`:

```rust
let mut ax = fig.axes(0, 0);
let x = ax.plot(&t, &pressure).x_data();
ax.plot(x, &pressure_filtered); // shares the x values that the first line copied
```

The name of a data array identifies it to tools and is never drawn: the viewer's [property editor](viewer.md#selecting-an-object) lists the data arrays of a figure in a group of their own, each named by its name, as "Data array (time (s))", or by its shape when it has no name. An identifier that names no data array is accepted by the plotting function and reported by [`validate`](#validating-a-figure), as the error `UnknownData` when it names no node of the figure and as `WrongNodeKind` when it names a node of another kind, such as an axes.

Two rules follow from sharing, and both are worth knowing before a program relies on it.

- **Editing a shared array changes every plot that refers to it.** A data array has one set of values, so replacing or appending to them, for example with the `replace_data` and `append_data` [edits](../reference/figure-schema.md#edits) that stream new values into a figure, changes every plot that draws the array. Plots whose data must change independently need arrays of their own, which is what passing values gives them.
- **A setter deletes the array it replaces only when that array is no longer used and has no name.** The setters that give an existing plot a new array, namely `size_data` and `colour_data` of a series, `colour_data`, `face_alpha` and `edge_alpha` of a surface, and `alpha` of an image, accept an identifier or values in the same way as plotting functions. The array that the setter replaces is removed from the figure only when no other plot refers to it and it has no name. An array copied from values has no name, so it is removed as soon as nothing draws it. An array made with `fig.data` always has a name, so it is kept even when no plot refers to it any more, and `validate` then reports it with the warning `UnusedData`, because it is saved with the figure and enlarges every file.

The [decimated time series](../gallery/decimated_timeseries.md) of the gallery shares its record between its plots in this way. The reasons for keeping data arrays as nodes of the figure, and for this deletion rule, are recorded in [ADR 0022](../adrs/0022-figure-nodes-in-one-identifier-space-and-panels.md), and the [figure schema](../reference/figure-schema.md#data-arrays) describes how data arrays are stored.

## Titles, labels and LaTeX

Axes titles and labels are set on the axes handle, and each setter returns the handle so that they can be chained.

```rust
ax.title("Pressure field")
    .xlabel("$x$ (m)")
    .ylabel(r"$\sigma_{xx}$ (Pa)")
    .zlabel("$z$");
```

A title is centred over the plot area unless `title_align` says otherwise. `title_align(TitleAlign::Left)` puts its left edge on the left edge of the plot area, not of the tile, which suits a long title that names the parameter a panel varies and the ones it holds fixed; `TitleAlign::Right` does the same on the right.

```rust
ax.title("Position of maximum camber $p$ ($m = 0.04$, $t = 0.12$)")
    .title_align(TitleAlign::Left);
```

The title of the figure is aligned in the same way with `Figure::title_align`, against the page inside its padding, and is centred on the page by default. The alignment belongs to the title and may be set before or after its text.

```rust
let fig = Figure::new()
    .title("Family of sections")
    .title_align(TitleAlign::Left);
```

A title or a label can be hidden without losing what it says. `title_visible(false)` on a figure, an axes, a panel or a colour scale, and `xlabel_visible(false)`, `ylabel_visible(false)` and `zlabel_visible(false)` on an axes, keep the text and the alignment, draw nothing and reserve no space, so the figure is laid out as it is without the title or the label; passing `true` shows it again, and setting the text again shows it too. A plot's `label_visible(false)` takes the plot out of every legend, as [legends](#legends) describes. Each of these setters leaves a node that has no title or label as it is.

```rust
ax.title("Pressure field").title_visible(false);
ax.xlabel("$x$ (m)").xlabel_visible(false);
```

A title, an axis label or a tick label too long for the page is drawn clipped by the edge of the page, and the scene warning `TextOutsidePage`, which names the axes or the figure and quotes the text, says so. It is returned by `fig.layout_warnings()` and in the report of an [export](#exporting-pdf), so a program learns of a clipped title without looking at the page.

Every piece of text is stored as its source. By default, segments delimited by `$…$` are typeset as LaTeX mathematics and the rest is set as plain text, so `"$x$ (m)"` shows an italic x followed by an upright unit. A literal dollar sign inside such text is written `\$`. Text that should be shown exactly as written, dollar signs included, is created with `Text::plain`:

```rust
ax.ylabel(Text::plain("Cost in $"));
```

Outside mathematics, `\texttt{…}` sets its argument in monospace, which suits code identifiers such as the name of a case or a file. IronLAB bundles no monospace font: the letters and digits are taken from the Mathematical Monospace alphabet of STIX Two Math, and every character, punctuation and spaces included, occupies a cell of the same width. Within the argument, an underscore may be written bare or as `\_`, so that an identifier can be pasted unchanged; `\{`, `\}`, `\$`, `\&`, `\%` and `\#` produce the character after the backslash, and a `$` is a literal dollar sign rather than the start of mathematics. Monospace text is copied from a PDF as the characters that were written. Inside mathematics, `\texttt` and `\mathtt` set letters and digits in the same alphabet, but follow the rules of mathematics, in which spaces are dropped and a bare `_` starts a subscript.

```rust
let fig = Figure::new().title(r"Polars of \texttt{naca4412_n160_polar30_re1e6_iter100}");
```

Outside mathematics, `\textbf{…}` sets its argument in STIX Two Text Bold, which is how the header rows of [grouped categorical rows](#cells-and-categorical-rows) are told apart from the rows beneath them. Its argument follows the same rules as that of `\texttt`: braces nested inside it group and are not printed, and the same escapes produce the character after the backslash. A `\texttt{` or `\textbf{` whose argument is never closed is drawn as written, and a warning says why.

Mathematics is typeset in STIX Two Math and plain text in STIX Two Text. Within mathematics, a hyphen is set as a minus sign and single letters are set in italic, as in TeX. A mathematical expression that the typesetter does not support does not prevent the figure from being built: its raw source is drawn in the text font, and the problem is reported as a warning, which the viewer shows in its [problems indicator](viewer.md#problems). Rust raw strings (`r"…"`) avoid doubling every backslash in LaTeX source.

## Axes properties

The remaining axes properties are also set on the axes handle.

| Method | Effect |
| --- | --- |
| `xlim(min, max)`, `ylim(min, max)`, `zlim(min, max)` | Fixes the range of an axis, and of every axes linked with it along that dimension. |
| `xscale(scale)`, `yscale(scale)`, `zscale(scale)` | Sets an axis to `Scale::Linear` or `Scale::Log`. |
| `xreverse(on)`, `yreverse(on)`, `zreverse(on)` | Reverses an axis, so that it runs from its upper limit to its lower limit; see [axis direction and ticks](#axis-direction-and-ticks). |
| `xticks(values)`, `yticks(values)`, `zticks(values)` | Places the ticks of an axis at the given values. |
| `xtick_step(step)`, `xtick_step_from(step, origin)` and the same for y and z | Places a tick at every multiple of the step, or at every `origin + k × step`, within the limits. |
| `xtick_labels(texts)`, `ytick_labels(texts)`, `ztick_labels(texts)` | Labels the ticks given by `xticks`, `yticks` or `zticks` with the texts, one per value. |
| `xtick_labels_hidden()`, `ytick_labels_hidden()`, `ztick_labels_hidden()` | Hides the tick labels of an axis, keeping its tick marks and the texts of the labels, and reserves no space for them. |
| `xtick_label_angle(degrees)`, `ytick_label_angle(degrees)`, `ztick_label_angle(degrees)` | Turns every tick label of an axis by the angle, anticlockwise from horizontal; see [turned tick labels and hidden axes](#turned-tick-labels-and-hidden-axes). |
| `xaxis_visible(on)`, `yaxis_visible(on)`, `zaxis_visible(on)` | Shows or hides an axis with its line, tick marks, tick labels and label, and gives its space to the plot area. |
| `xaxis_line_visible(on)`, `yaxis_line_visible(on)`, `zaxis_line_visible(on)` | Shows or hides the line of an axis alone; see [turned tick labels and hidden axes](#turned-tick-labels-and-hidden-axes). |
| `xtick_marks_visible(on)`, `ytick_marks_visible(on)`, `ztick_marks_visible(on)` | Shows or hides the tick marks of an axis alone, leaving its tick labels where they are. |
| `xaxis_side(side)`, `yaxis_side(side)`, `zaxis_side(side)` | Draws an axis on the low side of the plot (`AxisSide::Low`, the default: the bottom or the left), through its middle (`AxisSide::Centre`) or on its high side (`AxisSide::High`: the top or the right); see [axis sides](#axis-sides). |
| `aspect(aspect)` | Fixes the ratios of the drawn length of a unit of y, and of z, to that of a unit of x: `Aspect::Equal`, `Aspect::ratio(y)` or `Aspect::Ratio { y, z }`; see [equal aspect](#equal-aspect). |
| `aspect_adjust(adjust)` | Keeps a fixed aspect by shaping the plot area or the box to the limits (`AspectAdjust::Box`, the default) or by widening the limits (`AspectAdjust::Limits`). |
| `title_align(align)` | Aligns the title with the plot area: `TitleAlign::Centre` (the default), `Left` or `Right`. |
| `title_visible(on)` | Shows or hides the title, keeping its text and its alignment; a hidden title reserves no space. |
| `xlabel_visible(on)`, `ylabel_visible(on)`, `zlabel_visible(on)` | Shows or hides the label of an axis, keeping its text; a hidden label reserves no space. |
| `grid(on)` | Shows or hides grid lines along every axis. |
| `box_on(on)` | Draws the full outline of the plot box, or only the edges that carry tick labels. A three-dimensional axes with the box off keeps only the three edges that carry the ticks of x, y and z, and a cylindrical axes keeps only its floor. |
| `colour_scale()` | Returns the default [colour scale](colour.md) of the axes, which its colour-mapped plots share, so that its colourmap (MATLAB's `colormap`) and its limits (MATLAB's `clim`) can be set. |
| `view(azimuth_deg, elevation_deg)` | Sets the camera of a three-dimensional axes. |

Limits that are not set are chosen automatically from the data and rounded outwards to tick values. The x and y limits of contour, surface and image plots are the exact extent of their grid or of their pixel edges instead, so that the field fills the axes, as in MATLAB; other plots in the same axes that reach beyond the grid still extend the limits to the next tick value.

## Axis direction and ticks

An axis normally runs from its lower limit at the left or the bottom to its upper limit at the right or the top. `yreverse(true)` turns the y axis round, which is how a pressure distribution is drawn, with suction (negative $C_p$) upwards. The limits are still given lower bound first, and a datatip reports the values as they are stored:

```rust
let mut ax = fig.axes(0, 0);
ax.plot(&x, &cp).label("upper surface");
ax.ylabel("$C_p$").ylim(-2.0, 1.0).yreverse(true);
```

Reversing an axis changes only the direction in which it is drawn. Its automatic limits, its ticks and its scale are unchanged, and panning and zooming in the viewer move the data with the pointer as on any other axis. Linked axes share limits only, so a reversed axis may be linked with an unreversed one, and each keeps its own direction.

Ticks are automatic unless they are set. `xtick_step(0.2)` places a tick at every multiple of 0.2 within the limits, which gives a family of panels one shared regular grid, and `xtick_step_from(0.1, 0.05)` places them at 0.05, 0.15, 0.25 and so on. `xticks(values)` places them at explicit values. Ticks never change the limits, and a tick outside the limits is not drawn. Automatic ticks on a short axis with narrow manual limits always include at least three labelled ticks on a y axis, and at least two on an x axis, wherever the limits hold that many at a round step.

`xtick_labels(texts)` names explicit ticks one by one, which is how a categorical axis is made: there is no categorical axis type, and the categories are the ticks `0, 1, …, N − 1` named by their labels. A strip chart lists its rows from the top, so it also reverses its y axis:

```rust
let rows: Vec<f64> = (0..cases.len()).map(|k| k as f64).collect();
let mut ax = fig.axes(0, 0);
ax.scatter(&positions, &row_of_each_position);
ax.ylim(-0.5, cases.len() as f64 - 0.5)
    .yreverse(true)       // the first case at the top
    .yticks(&rows)
    .ytick_labels(cases); // one name per row
```

`ytick_labels_hidden()` keeps the tick marks of an axis but draws no labels and reserves no space for them, so that a panel beside one that names the rows, or the upper rows of a stack that shares one x axis, gives the space to its plot. Plot areas of equal [weight](legends.md#sizing-rows-and-columns-with-weights) are of equal size whatever their labels, so the two panels of a strip chart have plot areas of the same width although only one of them carries the names. Labels without explicit ticks, or of a different number, are reported by [`validate`](#validating-a-figure) as the error `InvalidTickLabels`, and a step that is not a finite positive number as the error `InvalidTicks`. The [categorical strip chart](../gallery/strip_chart.md) and the [pressure distribution](../gallery/pressure_distribution.md) of the gallery show both uses in full.

### Turned tick labels and hidden axes

Long category names collide when they are written level under a crowded axis. `xtick_label_angle(45.0)` turns every tick label of the x axis by 45 degrees anticlockwise from horizontal, so that the names rise to the right, and `xtick_label_angle(90.0)` stands them vertically. Each label is turned about its end nearest its tick, so a label still points at the tick it names: with a positive angle the end of each name lies just below its tick, and with a negative angle its start does. A label never comes closer to the plot than a level label does, and the layout reserves the space the turned labels take, so that they overlap neither the axis label nor a neighbouring axes, and none is clipped by the page. The angle applies to automatic, explicit and named labels alike; the common exponent `×10^k` of the axis stays level. Angles that differ by whole turns are the same angle, and 180 draws level labels upside down, centred on their ticks.

`xaxis_visible(false)` hides the x axis entirely: its spine (the bottom edge of the plot area, and the top edge when the box is on), its ticks, its tick labels and its label. No space is reserved for them, so the plot area grows into the space they would have taken. The grid lines of a hidden axis still follow `grid`, and its limits and scale still place the data. Hiding both axes removes the box, which consists of their spines. The plot areas of a row of axes stay aligned, so an axes beside one with turned labels keeps the same height whether or not its own x axis is shown.

The line, the tick marks, the tick labels and the grid lines of an axis are separate parts, and each is shown or hidden without the others. `xaxis_line_visible(false)` hides the line of the x axis, which is the bottom edge of the plot area together with the top edge when the box is on, or the line through the middle of an axis drawn there, and keeps its tick marks and labels. `xtick_marks_visible(false)` hides the tick marks and moves nothing. Hidden tick labels keep their texts and their angle, and `xtick_labels` shows them again. In a three-dimensional axes the line of an axis is only the line of an axis drawn through the middle, because the edges of the box belong to the box, and polar axes draw neither axis lines nor tick marks; the [figure schema](../reference/figure-schema.md#parts-of-an-axis) says what each part is in every projection.

```rust
let names = ["xpanel", "xbl", "xsolve", "xoper"];
let ticks = [0.0, 1.0, 2.0, 3.0];
let mut fig = Figure::new().tiles(2, 1);
let mut top = fig.axes(0, 0);
top.plot(ticks, [0.42, 0.18, 0.77, 0.35]);
top.xaxis_visible(false); // the panel below names the cases
let mut bottom = fig.axes(1, 0);
bottom.plot(ticks, [12.0, 31.0, 7.0, 19.0]);
bottom.xticks(ticks).xtick_labels(names).xtick_label_angle(45.0);
```

A three-dimensional axes draws its tick labels along the projected edges of its box, where a turn in the page has no agreed meaning, so it ignores the angle and [`validate`](#validating-a-figure) warns of it with `TickLabelAngleIgnored`; an angle that is not finite is the error `InvalidTickLabelAngle`. A hidden axis of a three-dimensional axes draws no tick marks, tick labels or label, and the box is drawn as before. The [equivalent functions](../reference/equivalent-functions.md#axes) map both settings to MATLAB, matplotlib and Plotly, and the [figure schema](../reference/figure-schema.md#axis) gives the exact rules. In the gallery, the [case by subroutine coverage matrix](../gallery/coverage_matrix.md) stands its column names vertically, the lower axes of [stacked, horizontal, floating and highlighted bars](../gallery/bar_variants.md) turn theirs by 30 degrees, and the [branch coverage occupancy matrix](../gallery/branch_coverage.md) hides its x axis.

### Axis sides

`yaxis_side(AxisSide::High)` moves the y axis to the right of the plot: its line, its tick marks, its tick labels and its label move together, and the space for them is reserved on the right instead of the left. `xaxis_side(AxisSide::High)` moves the x axis to the top, between the plot area and the title. `AxisSide::Centre` draws an axis through the middle of the plot area, with its labels on its low side and no space reserved, which is the textbook look of a function plotted about its origin. With the box on, the frame keeps its tick marks on every edge and only the labels follow the side. The side is a side of the page, so a reversed axis stays where it was put.

```rust
let mut ax = fig.axes(0, 0);
ax.plot(&t, &f);
ax.box_on(false)
    .xaxis_side(AxisSide::Centre)
    .yaxis_side(AxisSide::Centre);
```

In a three-dimensional axes the high side labels the box edge highest on the page for x and y, and the vertical edge furthest right for z, and the centre labels a line through the centre of the floor; the edge is chosen again as the view turns. The z axis of a cylindrical axes stands on the left wall by default, and `zaxis_side` moves it to the right wall or up the axis of the cylinder. Polar and spherical axes, and the angle and radius of a cylindrical axes, have no side to move to, so [`validate`](#validating-a-figure) warns of a side other than the low side there with `AxisSideIgnored`. The [figure schema](../reference/figure-schema.md#axis) gives the exact rules, and the gallery entry [Axis sides](../gallery/axis_sides.md) shows every side in every projection that honours it.

## Legends

A legend lists every plot of an axes that has a label, in the order the plots were added. The label of a plot is the text drawn beside its sample in the legend, and is set with `label`. `label_visible(false)` hides the label and keeps its text: the plot leaves the legend, as a plot without a label does, and the viewer still names it by the text. It is shown inside the plot area with `legend` and hidden with `legend_off`.

```rust
ax.plot(&t, &a).label("$S_1(x)$");
ax.plot(&t, &b).label("$S_2(x)$");
ax.legend(LegendLocation::SouthEast);
```

The [legends guide](legends.md) describes the locations of a legend and how to arrange its entries in columns, and explains legend panels, which occupy tiles of the layout so that several axes can share one legend.

## Linking axes

Linking the limits of several axes along a dimension keeps those limits equal: setting the limits of one axes, or panning or zooming it in the viewer, changes all of them. Automatic limits of linked axes are computed over the data of every axes in the group, so linked axes agree even before any limits are set.

```rust
let mut fig = Figure::new().tiles(1, 3);
let left = fig.axes(0, 0).id();
fig.axes(0, 0).plot(&t, &decay);
fig.axes(0, 1).semilogy(&t, &growth);
let right = fig.axes(0, 2).id();
fig.axes(0, 2).plot(&t, &growth);

// The outer panels share their time axis; the middle panel pans independently.
fig.link(Dim::X, &[left, right])?;
```

`link` returns an error if an identifier is not an axes of the figure. Linking axes that already belong to a group for the same dimension merges the groups, so `link(Dim::X, &[a, b])` followed by `link(Dim::X, &[b, c])` links `a`, `b` and `c` together. When a group is formed, every member takes the limits of the first axes given.

Linking also returns an error when a member cannot show the limits it would take, as a logarithmic axis cannot show a range that reaches zero. Axes that cannot share limits cannot be linked, so the whole call is refused and the figure keeps the links and the limits it had, rather than leaving a group that is linked in name only. Setting limits on a linked axes is refused for the same reason when any member of its group cannot show them.

Two shortcuts link every axes of the figure, as MATLAB's `linkaxes(ax, 'x')` and `linkaxes(ax, 'y')` do:

```rust
fig.link_all_x()?;
fig.link_all_y()?;
```

These link only the axes that exist when they are called, so they are called after every axes has been created. `fig.link_all(Dim::Z)` links the z limits of every axes. The [linked subplots](../gallery/subplots_linked.md) gallery entry shows rows, columns and arbitrary pairs linked in one figure.

## Three-dimensional axes

A three-dimensional axes is drawn through an orthographic camera described by its azimuth (the rotation about the vertical axis) and its elevation (the angle of the view above the x–y plane). The default view is MATLAB's, with an azimuth of −37.5° and an elevation of 30°. An axes becomes three-dimensional when it is created with `axes3`, when `view` is called on it, when any of `plot3`, `scatter3`, `contour3`, `quiver3`, `surf` or `mesh` adds a plot to it, or when an [image](#images) is placed on one of its walls with `plane`. `surface` and the image functions leave an axes as it is, so [`surface` in a two-dimensional axes](#surfaces-in-two-dimensional-axes) draws a pseudocolour plot.

```rust
let mut ax = fig.axes3(0, 0);
ax.surf(&x, &y, &z);
ax.xlabel("$x$").ylabel("$y$").zlabel("$z$").view(-37.5, 30.0).grid(true);
```

A series or quiver without z data in a three-dimensional axes lies in the plane z = 0. Faces, line segments, markers and images are drawn from back to front for the current view, except that an image on a face of the axes box is painted behind or in front of all of them, and each surface face has a single flat colour. Each segment of a line is placed by its own depth, so that a line passing through a surface is drawn behind it and in front of it where it should be. The reasons for this approach are recorded in [ADR 0010](../adrs/0010-pdf-export-with-a-raster-fallback.md), those for images in [ADR 0011](../adrs/0011-image-artists.md), and those for lines drawn by segment in [ADR 0025](../adrs/0025-series-replaces-line-and-scatter.md).

## Polar axes

A polar axes places each point by an angle and a radius. It has no axes of its own for them: x carries the angle and y the radius, so the limits, scale, direction, ticks and labels of those two axes apply to the angle and the radius, and every plotting function of a two-dimensional axes draws in it. `fig.polar_axes(row, col)` returns a polar axes with both grids on, so that the spokes and circles a polar plot is read by are drawn, and `make_polar` converts an existing axes. `polarplot` and `polarscatter` add exactly the series that `plot` and `scatter` add, converting the axes to polar first.

```rust
use ironlab::prelude::*;

// A cardioid microphone pattern, in decibels relative to the front.
let theta = linspace(0.0, 360.0, 361); // degrees, the default units
let gain: Vec<f64> = theta
    .iter()
    .map(|t| (20.0 * (0.5 + 0.5 * t.to_radians().cos()).abs().max(1e-6).log10()).max(-30.0))
    .collect();

let mut fig = Figure::new().size_mm(100.0, 100.0);
let mut ax = fig.polar_axes(0, 0);
ax.theta_zero(ThetaZero::North) // angle 0 points up the page, as on a compass
    .clockwise(true)            // angles increase clockwise
    .rlim(-30.0, 0.0);          // -30 dB at the centre, 0 dB at the rim
ax.polarplot(&theta, &gain).label("cardioid");
```

| Method | Effect |
| --- | --- |
| `theta_zero(zero)` | Sets the direction on the page in which angle 0 points: `ThetaZero::East` (the default), `North`, `West`, `South`, or `ThetaZero::Degrees(d)` for any angle anticlockwise from east. |
| `clockwise(on)` | Makes angles increase clockwise rather than anticlockwise. The direction is the direction of the x axis, so `clockwise(true)` is `xreverse(true)`. |
| `angle_units(units)` | Sets the units of the angles of the data: `AngleUnits::Degrees` (the default), `AngleUnits::Radians`, or `AngleUnits::PerTurn(n)` for `n` units to a turn, such as 24 hours or the number of categories of a radar chart. |
| `thetalim(min, max)` | Fixes the angular limits, which draw a sector rather than the full turn; it is `xlim` under a name that says what it does. |
| `rlim(min, max)` | Fixes the radial limits: the lower limit lies at the centre and the upper limit at the rim. It is `ylim`. |
| `rscale(scale)` | Makes the radius linear or logarithmic. It is `yscale`; the angle cannot be logarithmic. |
| `hole(fraction)` | Leaves the given fraction of the rim radius empty at the centre, and puts the lower radial limit on the edge of the hole. |
| `radial_axis_angle(angle)` | Draws the radial tick labels along the spoke at the given angle, in the units of the data, rather than halfway between the first two angular ticks. |

Automatic angular limits are always the full turn, whatever the data, and automatic radial limits start at the centre for a linear radius whose data holds no negative value. Angular tick labels are written in the units of the angle: `45°` for degrees, multiples of π such as `π/4` for radians, and plain numbers for other units. A polar axes is always drawn round, so it ignores [`aspect`](#equal-aspect), and [`validate`](#validating-a-figure) warns of an aspect other than automatic with `AspectIgnored`.

One rule decides how an artist is drawn in polar axes. **Direct artists**, which draw the data points themselves (series, contours, surfaces and quivers), join consecutive points with straight lines on the page, exactly as they do in Cartesian axes; they never interpolate between points, so a curve is drawn smoothly by sampling it finely, and a closed curve repeats its first point at its end, as the pattern above does at 360°. **Representing shapes**, which draw outlines made of edges at constant coordinates (bars, stairs, cells and the pixels of images), follow the axes: an edge at constant radius is an arc and an edge at constant angle is a spoke, so an upright bar becomes a wedge, a bar lying flat sweeps round the centre, and a cell or a pixel becomes an annular sector. A point whose radius lies below the lower radial limit, and so would lie beyond the centre, has no position and breaks a line, as a non-finite value does; nothing is reflected through the centre. A point beyond the rim is cut away at the rim.

A polar axes given a third dimension becomes a [cylindrical axes](#cylindrical-and-spherical-axes). The [figure schema](../reference/figure-schema.md#angular-axes) states every rule of angular axes exactly, and the [artists in polar axes](../reference/figure-schema.md#artists-in-polar-axes) section describes each artist. In the gallery, [Antenna directivity](../gallery/polar_directivity.md) draws a pattern with angle 0 at the north and clockwise angles, [Polar scatter](../gallery/polar_scatter.md) colours markers by data, [Fields on an angle–radius grid](../gallery/polar_field.md) draws a filled contour and a surface, [Sonar sweep in a polar sector](../gallery/polar_image.md) draws an image in a partial sector, [Radial and polar bars](../gallery/radial_bars.md) draws both orientations of bars, the second with a hole, and [Logarithmic radius](../gallery/log_radius.md) draws a line on a logarithmic radius. The viewer's gestures in polar axes are described under [panning](viewer.md#panning) and [zooming](viewer.md#zooming).

### Radar charts

A radar chart compares several items against the same criteria, one spoke per criterion. `spokes(labels)` prepares a polar axes for it: the angle is measured in one unit per spoke, so that spoke `k` lies at angle `k` and the data needs no conversion to degrees; the angular limits are fixed at the full turn; each spoke is labelled; spoke 0 points north and the others follow clockwise; and both grids are drawn. `radar(values)` then adds one item as an ordinary series through one value per spoke, with the first value repeated a turn later so that the outline closes, drawn with circle markers and filled translucently in its own colour down to the centre. The edges of the outline are straight, because a series is a direct artist.

```rust
let mut ax = fig.polar_axes(0, 0);
ax.spokes(&["Mass", "Cost", "Efficiency", "Noise", "Range"])
    .rlim(0.0, 1.0); // the radial labels lie between the first two spokes by default
ax.radar([0.55, 0.85, 0.60, 0.50, 0.55]).label("Baseline");
ax.radar([0.95, 0.45, 0.75, 0.70, 0.40]).label("Lightweight");
```

The axes has one radial scale, which every outline shares, so criteria measured in different units, or on which a lower value is better, are normalised before they are plotted, for example to the range from 0 for the worst item to 1 for the best. The fill of an outline goes down to the lower radial limit when it is fixed before `radar` is called, and to 0 otherwise. Values of the wrong number for the spokes are stored as given, and `validate` reports the mismatch as `ShapeMismatch`. The [Radar chart](../gallery/radar_chart.md) gallery entry compares three design candidates in this way.

### Polar histograms and wind roses

`polar_hist(angles)` draws a histogram of angles over one turn, converting the axes to polar axes. It wraps each finite angle into one turn of the angle units of the axes, so that −10° counts as 350° and 370° as 10°, and then bins the wrapped angles exactly as [`hist`](#histograms) does, with the range fixed to the whole turn, so that the last bin adjoins the first, and sixteen bins unless `bins` sets others. It returns the same `HistMut`, so `style(HistStyle::Step)` draws the outline of the bins, whose runs are arcs, and the record of the binning describes the wrapped angles.

```rust
let mut ax = fig.polar_axes(0, 0);
ax.theta_zero(ThetaZero::North).clockwise(true);
ax.polar_hist(&headings).bins(Bins::Count(24));
```

`wind_rose(directions, speeds, class_edges)` draws a wind rose: it converts the axes to polar axes in degrees with north up and bearings clockwise, bins the directions into sixteen sectors centred on the compass points, so that the sector of north spans north itself, and bins the speeds into the classes between consecutive edges. A class holds the speeds from its lower edge up to, but not including, its upper edge, and the last class is open above its edge. Each class is a series of bars stacked on the classes below it, labelled by its range of speeds, such as `2–4`, and its values are the percentages of all the observations whose direction and speed are both finite. A speed below the first edge is a calm: it counts towards the total but is drawn in no class, so the petals then sum to less than 100. The function returns the [`bars`](#bar-charts) helper of the classes, through which the gap between petals and the style of each class are set.

```rust
let mut ax = fig.polar_axes(0, 0);
ax.wind_rose(&directions, &speeds, [0.5, 2.0, 4.0, 6.0, 8.0]);
```

The [Polar histograms](../gallery/polar_histogram.md) gallery entry draws the headings of waves both as bars and as steps, and the [Wind rose](../gallery/wind_rose.md) entry draws a year of hourly wind.

## Cylindrical and spherical axes

A cylindrical axes places each point by an angle about its central axis, a distance from that axis and a height along it, carried on x, y and z; a spherical axes places each point by an azimuth, a polar angle and a distance from its centre, carried on x, y and z. Both are three-dimensional axes, seen through the same camera as a Cartesian one and rotated, zoomed and panned in the viewer in the same way, and every plotting function of a three-dimensional axes draws in them unchanged: `plot3`, `scatter3`, `surf`, `mesh`, `contour3`, `quiver3` and images on any plane. Bars, stairs and cells are drawn only in two-dimensional axes, as in Cartesian three-dimensional axes.

| Function | Effect |
| --- | --- |
| `fig.cylindrical_axes(row, col)` | Returns the axes of the tile as a cylindrical axes, creating or converting it. A new cylindrical axes has its x and y grids on, which draw the spokes and circles of its floor. An axes that is already cylindrical keeps its camera, its polar view and its grids. |
| `fig.spherical_axes(row, col)` | Returns the axes of the tile as a spherical axes, creating or converting it. A new spherical axes has all three grids on, which draw its spokes and its circles of constant radius. An axes that is already spherical keeps its camera, its spherical view and its grids. |
| `make_cylindrical()` | Converts the axes to cylindrical axes, keeping its artists, its camera when it has one and its polar view when it is polar. |
| `make_spherical()` | Converts the axes to spherical axes, keeping its artists, its camera when it has one and the angle units of a polar or cylindrical axes. |
| `polar_angle(PolarAngle)` | Measures the polar angle of a spherical axes up from the X–Y plane (`PolarAngle::Elevation`, the default, as in antenna patterns and geography) or down from +Z (`PolarAngle::Inclination`, as in physics), converting the axes to spherical axes. |

A polar axes becomes cylindrical, keeping its polar view, when a three-dimensional plotting function adds a plot to it or when `view` is called on it, so a polar plot given a height keeps the directions of its angles. The setters of the polar view, `theta_zero`, `clockwise`, `angle_units`, `hole` and `radial_axis_angle`, apply to a cylindrical axes as to a polar one, with angle 0 measured from the +X edge of the box, and `angle_units` sets both angles of a spherical axes.

```rust
use ironlab::prelude::*;

// The gain of an antenna in every direction, as a balloon coloured by the gain.
let azimuth = linspace(0.0, 360.0, 73);
let elevation = linspace(-90.0, 90.0, 37);
let gain = Matrix::from_fn(37, 73, |row, col| {
    let (az, el) = (azimuth[col].to_radians(), elevation[row].to_radians());
    (20.0 * (0.5 * (1.0 + el.cos() * az.cos())).powi(2).max(1e-3).log10()).max(-30.0)
});
let radius = gain.map(|g| g + 30.0);

let mut fig = Figure::new();
let mut ax = fig.spherical_axes(0, 0);
ax.surf(&azimuth, &elevation, &radius).colour_data(&gain);
ax.zlim(0.0, 30.0);
assert!(fig.validate().is_valid());
```

The angles take automatic limits of their whole range whatever the data: the full turn for the angle of a cylinder and the azimuth of a sphere, and a quarter turn either side of the equator for an elevation, or half a turn down from the north pole for an inclination. The radius starts at 0 for data that holds no negative radius, as in a polar axes. A cylindrical axes keeps its [aspect](#equal-aspect) as the ratio of a unit of height to a unit of radius, so `aspect(Aspect::Equal)` draws a tank in its true proportions; a spherical axes is always drawn as a sphere and ignores its aspect.

The rule of the two kinds of artist holds in three dimensions. A series, a contour, a surface and a quiver join their mapped points with straight chords, so a helix is drawn by supplying a point every few degrees and a surface face is the quadrilateral of its four grid nodes. Each pixel of an image follows the axes: on the floor of a cylinder an image is a disc, on its wall it wraps round at a fixed radius, and on the X–Y plane of a spherical axes, which holds the azimuth and the polar angle at a fixed radius, it wraps the sphere as a globe whose far side is hidden by its near side.

The frame is made of circles rather than the edges of a box. A cylindrical axes draws the rim of its floor, with the angle labels outside it and the radial labels along a spoke, the z axis on its left wall with its labels outside it (or on its right wall, or up its centre, as [axis sides](#axis-sides) describes), and, when the box is on, the rim of its top and the two lines that outline its wall. A spherical axes draws its equator, which carries the azimuth labels, the meridian of azimuth 0, which carries the polar-angle labels all the way round, and the radial axis along azimuth 0. Each line of the outer frame is painted behind the plots where it lies behind the centre of the box and in front of them where it lies in front, and a line inside the volume, such as the z axis of a cylinder or the radial axis of a sphere, is hidden by the plots in front of it. Each kind of axes is fitted to its plot area by the sphere that encloses what it draws, less the room its tick labels take round the frame, so a sphere nearly fills the shorter side of the plot area and keeps its size as it turns. The [figure schema](../reference/figure-schema.md#angular-axes) states every rule exactly, and [artists in cylindrical and spherical axes](../reference/figure-schema.md#artists-in-cylindrical-and-spherical-axes) describes each artist. In the gallery, [Membrane mode in cylindrical axes](../gallery/cylindrical_surface.md) draws a surface over a disc, [Helix in cylindrical axes](../gallery/helix.md) draws a helix and its tangents, [Antenna balloon in spherical axes](../gallery/antenna_balloon.md) draws a radiation pattern coloured by its gain, and [Globe in spherical axes](../gallery/globe_image.md) wraps an image round a sphere with a route over it.

## Parameters

Parameters are named values that describe a figure, such as the conditions of the experiment or simulation that produced its data. They do not change the drawing; they are saved with the figure so that collections of figures can be sorted, filtered and searched. A parameter is set with the `parameter` builder method, and its value may be a `bool`, an integer, an `f64` or a string:

```rust
let fig = Figure::new()
    .title("Wake behind a cylinder")
    .parameter("reynolds_number", 3900.0)
    .parameter("mesh_cells", 2_400_000)
    .parameter("solver", "LES")
    .parameter("converged", true);

assert_eq!(fig.parameters()["mesh_cells"], Parameter::Integer(2_400_000));
```

Setting a parameter again with the same name replaces its value. `fig.parameters()` returns every parameter in ascending order of name. Each value keeps its kind when the figure is saved in either format, so the number `3900.0` never reloads as an integer; how parameters are stored is described in the [figure schema reference](../reference/figure-schema.md#parameters).

Parameters are what the viewer's [figure browser](viewer.md#the-figure-browser) filters, orders and groups a collection of figures by; when to reach for a parameter rather than a tag is covered in [describing figures](describing-figures.md).

## Tags

A tag is a free word describing a figure, such as `surface` or `piv`. Tags are what parameters cannot be: a figure carries any number of them, and none of them is a name with a value under it. The Reynolds number is a parameter; `wake` is a tag. Like parameters, tags are never drawn.

```rust
let fig = Figure::new()
    .title("Wake behind a cylinder")
    .tag("wake")
    .tag("piv")
    .parameter("reynolds_number", 3900.0);

assert_eq!(fig.tags(), ["wake", "piv"]);
```

Tags are kept in the order they were given. A tag must not be empty, and adding the same tag twice is an error, which [`validate`](#validating-a-figure) reports as `InvalidTag`; tags are compared exactly, so `Surface` and `surface` are distinct tags.

Tags, with parameters, are what the [figure browser](viewer.md#the-figure-browser) filters and groups by, and between them they are the whole of what it has to work with (see [describing figures](describing-figures.md)): the viewer reads no properties off a figure of its own accord, so a figure is found by the words its author gave it and by its title. Tag a figure with whatever someone might later look for — what it shows, what it demonstrates, which study it belongs to — including things the figure's own structure would suggest, such as `surface`, if those are words anyone would search by. Which of them belong in a tag and which in a parameter is covered in [describing figures](describing-figures.md).

A tag need not be shared with another figure to be worth adding. The browser lists every tag it finds, with the number of figures behind each, so a tag carried by a single figure is how that figure is found rather than a tag wasted: the list of tags is itself what tells a reader what the collection can be narrowed by.

Tags were called labels before the word label was kept for text that is drawn beside what it identifies, such as an axis label or the label of a plot; the vocabulary is recorded in [ADR 0023](../adrs/0023-titles-labels-names-and-tags.md).

## Equal aspect

Where the data is geometry, such as an aerofoil section, a mesh or a map, one data unit must be drawn at the same length along every axis, or the figure misrepresents the shape. `aspect(Aspect::Equal)` asks for that, as MATLAB's `axis equal` and matplotlib's `set_aspect("equal")` do, and `aspect(Aspect::ratio(r))` draws a unit of y `r` times as long as a unit of x, as MATLAB's `daspect` does. On a logarithmic axis the unit is one decade.

```rust
let mut ax = fig.axes(0, 0);
ax.plot(&x, &y);
ax.aspect(Aspect::Equal)
    .aspect_adjust(AspectAdjust::Limits) // or AspectAdjust::Box, the default
    .xlim(-0.2, 1.2)
    .ylim(-0.4, 0.4)
    .xtick_step(0.2)
    .ytick_step(0.2);
```

The aspect is kept once the margins of the layout are known, so it survives a change of fonts, of tick labels or of the figure size, and it is kept by export and while the figure is panned and zoomed in the viewer. `AspectAdjust::Box` keeps the limits exactly as they are, manual or automatic, and shrinks the plot area along one dimension, centred in its tile. `AspectAdjust::Limits` keeps the plot area and widens the limits of the axis that is too short for it, symmetrically about their centre; manual limits are then the least range shown, and only the axis that must grow is widened. Axes [linked](#linking-axes) along a dimension widen together, and every panel of a linked family keeps its aspect. Panels linked in both x and y whose plot areas differ in shape cannot all keep the aspect by widening shared limits, so they keep it by their plot areas instead, and a warning says so; `AspectAdjust::Box` is the adjustment to choose for such a family.

A three-dimensional axes keeps a fixed aspect in the same two ways. With `AspectAdjust::Box` the limits are kept and the sides of the box take the lengths of the ranges, so that an isosurface or a sphere is drawn with its true shape; with `AspectAdjust::Limits` the box stays a cube and the shorter ranges widen about their centres. `Aspect::Ratio { y: 1.0, z: 4.0 }` draws a unit of z four times as long as a unit of x, the vertical exaggeration of a terrain map. The box keeps its proportions however the view is rotated, zoomed or panned.

```rust
let mut ax = fig.axes(0, 0);
ax.surf(&x, &y, &height);
ax.aspect(Aspect::Ratio { y: 1.0, z: 4.0 }); // the height drawn four times as long
```

[`validate`](#validating-a-figure) reports a ratio of y or of z that is not a finite positive number as the error `InvalidAspect`, on two-dimensional axes too, which ignore the ratio of z. The [NACA 4-digit family sheet](../gallery/aerofoil_family.md), the [equal aspect](../gallery/equal_aspect.md) figure and [equal aspect in three dimensions](../gallery/equal_aspect_3d.md) of the gallery show both adjustments, and the decision is recorded in [ADR 0019](../adrs/0019-axis-direction-ticks-blended-coordinates-and-aspect.md#the-aspect-of-an-axes-is-kept-everywhere).

## Validating a figure

The builder never panics because of inconsistent input, such as arrays of different lengths or an axes placed outside the tile layout. Such problems are found by `validate`, which returns a report of errors and warnings:

```rust
let report = fig.validate();
if !report.is_valid() {
    for issue in &report.errors {
        eprintln!("{}", issue.message);
    }
}
```

Exporting and showing a figure validate it first, and return `Error::Invalid` with the report when it has errors. Warnings do not prevent a figure from being exported or shown: they describe an artist that is drawn with less than its data holds, or not at all. Each warning names the artist it concerns and has a kind that says why. `NonPositiveOnLogAxis` reports data that a logarithmic axis cannot show, and `NothingToDraw` an artist whose data gives it nothing to draw: a line, scatter or quiver of no points, an image with no rows or no columns, or a contour or surface whose field has no rows or no columns or a single row or a single column, between whose nodes there is no cell. Empty and singleton data are valid in every artist, so a figure built before its data arrives is valid at every step, and the warning is how a program learns that an artist is missing from the picture:

```rust
use ironlab::IssueKind;

let report = fig.validate();
for issue in &report.warnings {
    if issue.kind == IssueKind::NothingToDraw {
        eprintln!("{:?} is not drawn: {}", issue.node, issue.message);
    }
}
```

The reasons for reporting an artist with nothing to draw as a warning rather than an error are recorded in [ADR 0012](../adrs/0012-empty-and-singleton-data.md). The same warning is reported for a legend panel that has nothing to list. The warning `UnusedData` reports a data array that no plot refers to, as described in [sharing data between plots](#sharing-data-between-plots). A further warning, `OverlappingCells`, reports two axes or panels whose cells share a tile of the layout, so that one is drawn over the other. The errors and warnings that concern legends and the sizes of the rows and columns of the tile layout are described in the [legends guide](legends.md).

## Saving and loading

A figure is saved in the format named by the extension of the file. A `.fig` file holds the default Protocol Buffers encoding, which is compact and fast to read even for large data. A `.json` file, conventionally named `.fig.json`, holds the JSON encoding, which can be read and edited as text and is useful for debugging and for other tools. Both encodings are described in the [figure schema reference](../reference/figure-schema.md#encodings).

```rust
fig.save("pressure.fig")?;
let fig = Figure::load("pressure.fig")?;

fig.save("pressure.fig.json")?;
let fig = Figure::load("pressure.fig.json")?;
```

Extensions are matched without regard to case. Any other extension, or none, makes `save` and `load` fail with `Error::UnsupportedFormat`, without writing or reading a file. `save_json` and `load_json` write and read JSON whatever the extension, and `to_protobuf` and `from_protobuf` convert a figure to and from the bytes of a `.fig` file, for example to send it to another process.

A figure is saved even if it has validation errors, so that it can be inspected or repaired later. Loading fails with `Error::Ir` if the file declares an incompatible schema version or does not describe a figure in the format of its extension. The viewer writes the same two formats, in the same way, with its [Save figure…](viewer.md#saving-the-figure) button, and the `<ironlab-figure>` element reads both to show a figure live in a web page, as described in [embedding figures in a web page](embedding.md). A loaded figure can be extended with the same builder methods as a new one. Properties that the builder does not cover are reached through `fig.ir_mut()`, which returns the underlying figure model.

## Exporting PDF

`export_pdf` writes the figure as a single-page PDF:

```rust
fig.export_pdf("pressure.pdf")?;
```

The page of the PDF is exactly the size of the figure, with no margins, and all text is embedded as real, selectable text in subsets of the bundled fonts. A plot hidden through its visibility flag (for example from the viewer's legend) is left out of the PDF.

`export_pdf` returns an `ExportReport` of what was left off the page and of what reached it other than as vectors: the validation warnings of the figure (see [validating a figure](#validating-a-figure)), the warnings the scene compiler raised while drawing it, such as a piece of LaTeX the typesetter does not support, and the warnings of the exporter itself. Each names the node it concerns. All three lists are empty for a figure from which nothing was left out and whose every artist is on the page as vectors, so a program can test the report to decide whether the figure is finished, and nothing is printed or logged:

```rust
let report = fig.export_pdf("pressure.pdf")?;
for issue in &report.validation {
    eprintln!("{:?}: {}", issue.node, issue.message);
}
for warning in &report.scene {
    eprintln!("{:?}: {}", warning.node, warning.message);
}
for warning in &report.export {
    eprintln!("{:?}: {}", warning.node, warning.message);
}
```

The first two lists overlap where the compiler leaves out an artist that validation warned of, and differ where the compiler finds a reason that validation cannot see. A program that wants one reason per artist reads `validation`; one that wants every reason reads both. The third list, `export`, says what the exporter drew as an image and why (`RasterisedForSize`, `RasterisedForWarp`, `RasterisedForDepth` or `RasterisedByRequest`, see the two sections below) and which three-dimensional axes it could not verify (`Unverified`, with its cause). Every raster on the page is explained there, so a page that a program expects to be wholly vector can be checked by testing that the list is empty. A caller that does not need the report can drop it, as `fig.export_pdf("pressure.pdf")?;` does.

### Dense surfaces

A surface is drawn as one filled path per face, so a surface of a hundred thousand faces is a hundred thousand paths: the file grows in proportion, and readers become slow to open it, for detail no printer can resolve. IronLAB therefore draws a surface of **ten thousand faces or more** as an image instead. The image is rendered by the same pipeline that draws the interactive viewer, at **600 dots per inch** by default, so it shows exactly what is on screen at a resolution suitable for print. Everything else on the page — the axes, ticks, tick labels, axis labels, titles, legends and every other artist — stays vector, and all text stays selectable.

Ten thousand faces is where the two representations cost about the same. On a figure of the default size at the default resolution, a surface of 4900 faces is 59 KiB as vectors and 98 KiB as an image, one of 9801 faces is 112 against 105 KiB, and one of 39 601 faces is 618 against 115 KiB.

`export_pdf_with` overrides both the decision and the resolution through `PdfExport::raster`:

```rust
use ironlab::{PdfExport, RasterOptions, RasterPolicy};

// Never rasterise, whatever the surface costs: the figure is going to be edited in Inkscape.
fig.export_pdf_with("pressure.pdf", PdfExport {
    raster: RasterOptions {
        policy: RasterPolicy::Never,
        ..RasterOptions::default()
    },
    ..PdfExport::default()
})?;

// Always rasterise, at 1200 dots per inch, because the figure will be printed at full page size.
fig.export_pdf_with("pressure.pdf", PdfExport {
    raster: RasterOptions {
        policy: RasterPolicy::Always,
        dpi: 1200.0,
        ..RasterOptions::default()
    },
    ..PdfExport::default()
})?;

// Rasterise from five thousand faces upwards, at the default resolution.
fig.export_pdf_with("pressure.pdf", PdfExport {
    raster: RasterOptions {
        policy: RasterPolicy::Auto { cells: 5_000 },
        ..RasterOptions::default()
    },
    ..PdfExport::default()
})?;
```

Rendering the image needs a graphics adapter. A figure with nothing dense in it is exported without one, as it always was, so exporting on a machine without a GPU only fails for a figure that must be rasterised — and then it fails with a message naming `RasterPolicy::Never` rather than quietly writing something else. A dense artist drawn as an image is reported in the `export` list of the report as `RasterisedForSize`, with its cell count.

An image on a [logarithmic axis](#images-on-logarithmic-axes) is dense content of the same kind, because a PDF writes it as one filled path per pixel; its pixels count as cells against the same threshold, and an image drawn as a raster for that reason is reported as `RasterisedForWarp`, with its pixel count.

### Three-dimensional axes in PDF

The viewer draws the artists of a three-dimensional axes with a depth buffer, so that surfaces, lines, markers and images which cross one another are shown correctly wherever they cross. A PDF has no depth buffer: it can only paint one thing over another in a fixed order. `export_pdf` therefore proves, for each three-dimensional axes, whether painting its artists back to front shows the same picture as the depth buffer, by rendering the axes both ways through the viewer's own renderer at the export resolution. Where the two agree, the axes is written as vector paths, as a single `surf` or `contour3` is. Where they differ, as for two surfaces that intersect, arrows standing on a surface, a line lying along one, a sharply folded wireframe whose edges show through its folds by the width of the depth bias, or a translucent surface with something behind it that comes after it in the painter's order, the depth-tested render is embedded as an image, exactly as a dense surface is, and the report says so as `RasterisedForDepth`. The depth buffer draws the opaque artists of the axes first and the translucent ones after them, without letting a translucent face or image hide anything, so the depth-tested render shows through a translucent surface whatever the order. Two renders agree when no patch of six points differs by more than four levels of 255 on average, which admits the slivers that anti-aliasing leaves along the shared edges of faces and refuses any misdrawn face, marker or stretch of line.

`export_pdf_with` overrides the decision through `PdfExport::raster` and `RasterOptions::depth`:

```rust
use ironlab::{DepthPolicy, PdfExport, RasterOptions};

// Write the axes as vectors back to front whatever they show, for a figure that will be edited by hand; the report
// carries an `Unverified` warning for each three-dimensional axes.
fig.export_pdf_with("field.pdf", PdfExport {
    raster: RasterOptions {
        depth: DepthPolicy::Vector,
        ..RasterOptions::default()
    },
    ..PdfExport::default()
})?;

// Embed the depth-tested render of every three-dimensional axes without checking, which needs a graphics adapter
// and is reported as `RasterisedByRequest`.
fig.export_pdf_with("field.pdf", PdfExport {
    raster: RasterOptions {
        depth: DepthPolicy::Raster,
        ..RasterOptions::default()
    },
    ..PdfExport::default()
})?;
```

Verifying an axes uses a graphics adapter. Without one the default policy still writes the page, back to front, and reports each three-dimensional axes as `Unverified` with the cause `NoAdapter`; see [running without a graphics device](#running-without-a-graphics-device).

### Including a figure in a LaTeX document

Set the size of the figure to the size it should have on the printed page, for example the width of the text column, and include the PDF without scaling it:

```latex
\usepackage{graphicx}
...
\begin{figure}
  \centering
  \includegraphics{pressure.pdf}
  \caption{The pressure field.}
\end{figure}
```

Including the figure unscaled keeps text at the font size set in IronLAB, so a 9 pt label is 9 pt on the page. Passing `width=` or `scale=` to `\includegraphics` rescales the text and line widths with the rest of the figure. The PDF works with pdfLaTeX, XeLaTeX and LuaLaTeX, none of which need the `--shell-escape` option to include it. A publication that is also read on the web can carry the figure itself beside the PDF, so that a reader explores it and exports the same PDF from the page; see [embedding figures in a web page](embedding.md).

## Exporting PNG

`export_png` writes the figure as a PNG image, for a slide, a web page, the [fallback content](embedding.md#fallback-content) of an embedded figure or a quick look at what a program produced:

```rust
fig.export_png("pressure.png")?;
```

The image is the figure as the viewer and the [gallery](../gallery/index.md) draw it, rendered by the same engine at the size of the figure and at 150 dots per inch (`ironlab::DEFAULT_PNG_DPI`), with an alpha channel, so a figure with a transparent background stays transparent. `export_png_with` chooses the resolution through `PngExport::dpi`:

```rust
use ironlab::PngExport;

// A figure for a printed poster, at 300 dots per inch.
fig.export_png_with("pressure.png", PngExport {
    dpi: 300.0,
    ..PngExport::default()
})?;
```

The image is `round(width_pt · dpi / 72)` by `round(height_pt · dpi / 72)` pixels, where `width_pt` and `height_pt` are the size of the figure in points, so a figure of 160 by 100 mm is 945 by 591 pixels at the default resolution and the PNG agrees with the PDF on the physical size of the figure to within half a pixel.

Because the whole image is drawn by the renderer, every PNG export needs a graphics adapter; a machine without a graphics device provides one through a software adapter, see [running without a graphics device](#running-without-a-graphics-device), and without any adapter the export fails with a message naming the remedy. Both functions return the same `ExportReport` as `export_pdf`, holding the validation warnings of the figure and the warnings the scene compiler raised while drawing it; its `export` list is always empty, because nothing in a PNG is rasterised selectively. The PDF remains the format for print, where text stays selectable and lines stay vector; see [exporting PDF](#exporting-pdf).

## Figures for slides

A figure drawn for print has lines and text that are too fine to read on a projector. Rather than building a second figure, draw the same one heavier with `embolden`. The three steps are `Embolden::Regular`, the default, `Embolden::Medium` and `Embolden::Semibold`:

```rust
use ironlab::Embolden;

let fig = Figure::new().embolden(Embolden::Medium);
```

An export can draw a figure at another step without changing it, so one figure gives both the PDF for the paper and the image for the slides:

```rust
use ironlab::{Embolden, PdfExport, PngExport};

fig.export_pdf("pressure.pdf")?;
fig.export_png_with("pressure-slide.png", PngExport {
    embolden: Some(Embolden::Semibold),
    ..PngExport::default()
})?;
fig.export_pdf_with("pressure-slide.pdf", PdfExport {
    embolden: Some(Embolden::Semibold),
    ..PdfExport::default()
})?;
```

Each step draws plain text in a heavier designed face and thickens every line and edge in proportion, while bold text and mathematics are thickened to match. Marker sizes, tick lengths and spacing are unchanged, because a marker's size can represent data. The [figure schema](../reference/figure-schema.md#emboldening) describes exactly what each step changes, and the property can also be changed in the viewer's [property editor](viewer.md#the-property-editor).

## Running without a graphics device

Nothing in IronLAB needs a window: exporting a figure, rendering the documentation gallery and running the tests all draw through the same headless renderer, so they run on a server, in a container and in continuous integration. What they need, for some figures, is a graphics adapter for wgpu to draw with.

- Verifying a three-dimensional axes for [export](#three-dimensional-axes-in-pdf), and drawing one as an image, needs an adapter.
- Drawing a [dense surface](#dense-surfaces) as an image needs an adapter.
- [Exporting PNG](#exporting-png) needs an adapter, because the whole image is drawn by the renderer.
- Everything else, including every two-dimensional figure and a three-dimensional figure exported with `DepthPolicy::Vector`, needs none.

A machine without a graphics device uses a software adapter, which wgpu finds like any other:

| Platform | Software adapter |
| --- | --- |
| Debian and Ubuntu, including containers and GitHub's Linux runners | lavapipe, Mesa's Vulkan rasteriser: `apt-get install mesa-vulkan-drivers` |
| Fedora | `dnf install mesa-vulkan-drivers` |
| Arch | `pacman -S vulkan-swrast` |
| Windows | WARP, the Direct3D 12 software adapter, which is part of the operating system |
| macOS | Metal, which is always present |
| Anywhere Mesa cannot be installed | [SwiftShader](https://github.com/google/swiftshader), a portable Vulkan driver, pointed to by the `VK_ICD_FILENAMES` environment variable |

The `WGPU_BACKEND` environment variable selects a backend (`vulkan`, `metal`, `dx12` or `gl`) and admits no fallback when it is set, so leave it unset unless one backend must be forced.

With no adapter at all, an export that only needs to verify a three-dimensional axes still succeeds: the axes is written back to front and the report carries an `Unverified` warning whose message names the missing adapter and the remedy. An export that must draw an image, because the options force one or a dense surface needs one, fails with the same message rather than writing something else.

In the browser the graphics device is the browser's own, through WebGPU or, failing that, WebGL2, and a figure [embedded in a web page](embedding.md) needs one of the two: without either, the page keeps the still image the author placed in the element instead of drawing the live figure. The live figures of the [gallery](../gallery/index.md) need one of them for the same reason.

## Opening the viewer

There are three ways to open figures in the interactive viewer, whose controls are described in [using the viewer](viewer.md). When more than one figure is open, the viewer shows one at a time and its [figure browser](viewer.md#the-figure-browser) narrows the collection down to the one to look at.

- **From a program.** `fig.show()` opens the figure in a window and blocks until the window is closed. It consumes the figure; save or export it first if it is needed afterwards. On macOS the window must be opened from the main thread, so `show` is called from `main` or code that `main` calls directly.

    ```rust
    fig.show()?;
    ```

- **From saved files.** The viewer binary opens one or more `.fig` or `.json` files, choosing the format of each file from its extension:

    ```sh
    cargo run -p ironlab-viewer -- pressure.fig velocity.fig.json
    ```

- **From the gallery.** The gallery binary opens every example figure, or only the figures whose slugs are given:

    ```sh
    cargo run -p ironlab-gallery -- view
    cargo run -p ironlab-gallery -- view surf legend_toggle
    ```

The gallery binary also writes the PDF, `.fig` file, `.fig.json` file and PNG image of every example into a directory with `cargo run -p ironlab-gallery -- export <dir>`.

A saved figure can also be shown live in a web page, where a reader explores it with the viewer's own gestures without installing anything, as described in [embedding figures in a web page](embedding.md).
