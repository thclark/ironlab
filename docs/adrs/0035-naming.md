# ADR 0035: Naming: British spelling, units and arrays

**Status:** Accepted

**Related:** [ADR 0001](0001-retained-figure-ir-and-protobuf-wire-format.md), [ADR 0034](0034-properties-are-grouped-by-the-part-they-draw.md)

## Context

The documentation was written in British English, while most names in the code used American spelling, such as `color`, `center`, `gray` and `normalize`. Because the JSON keys, the Protocol Buffers names, the property paths and the facade are generated from or mirror those names, the mixture reached every user of the format.

Other names were inconsistent too. Most measurements on the page named their unit, as in `width_pt`, but a tick label angle in degrees and an array of marker sizes in points did not. Some arrays carried the suffix `_data`, one was called `c`, and others, such as `alpha`, had no suffix.

## Decision

### British spelling

Every name the project controls is spelt in British English: types, fields, variants, functions, files, JSON keys, Protocol Buffers names, property paths, facade methods, gallery names and documentation. For example, `color` becomes `colour`, `colormap` becomes `colourmap`, `center` becomes `centre`, `gray` becomes `grey` and `normalize` becomes `normalise`.

Names that belong to other software are quoted as that software spells them. These include the types and functions of dependencies, such as egui's `Color32`, CSS properties, and the functions of MATLAB, matplotlib and Plotly in comparisons, such as `colorbar`. Released ADRs are not edited.

### Units

A property that is a physical measurement ends in its unit: `_pt`, `_mm` or `_deg`. A property without a unit suffix is in data units, a fraction or a plain number. Where a name could be mistaken for a measurement, it says what the number is, as in `head_fraction`.

### Arrays

No property name carries a suffix that marks it as an array. A property of an artist that holds one value per element, such as `colour` or `size_pt`, is the NodeId of a data array, as `x` and `alpha` are. The single value for the whole artist belongs to the part that it styles, such as `line.colour` or `marker.size_pt`.

### Prefixes

A property takes the name of a part as a prefix only where an artist has two of the same kind. A surface has `face_alpha` and `edge_alpha`, and a scalar image has `alpha`.

## Alternatives considered

### American spelling throughout

American spelling would match CSS, most dependencies and the plotting libraries that IronLAB is compared with, so a user moving from matplotlib would type the same words. However, the project is written in British English, and one consistent language in the model, the code and the documentation matters more than matching the spelling of other software. An agent or program writing a figure reads the schema, which states every name.

### Names without units

Names such as `width` and `size` would be shorter. However, the width of a line in points and the width of a bar in data units would then look the same.

### A suffix for arrays

A suffix such as `_data` would mark every array. However, the place of a property already shows it, and combined with a unit, as in `size_pt_data`, the suffix leaves it unclear whether the values are in points or in data units.
