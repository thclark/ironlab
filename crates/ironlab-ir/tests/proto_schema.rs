//! The generated `.proto` files of the `.fig` format: that they compile, follow the
//! package conventions, pass `buf lint`, detect incompatible changes with `buf breaking`,
//! and describe exactly the bytes that the encoder writes.
//!
//! # Field numbers
//!
//! Explicit numbering is not tested here. The `proto_file!` macro that declares the wire
//! types has no syntax for a field, oneof variant or enum value without a number, so an
//! implicit number cannot compile. A number or name used twice in one message or enum,
//! including a reserved number or name, makes the rendering of the files panic; the unit
//! tests of `wire::schema` show this, together with the rendering of `reserved`
//! statements. The generated files are also compiled here, which
//! `the_schema_compiler_rejects_duplicate_numbers_and_names` shows to be a second guard.
//!
//! # Wire compatibility in CI
//!
//! The `.proto` files are build artefacts, so `buf breaking` cannot compare against a
//! committed copy or a Git reference; CI generates the files of both the base branch and
//! the pull request and compares the two directories:
//!
//! ```sh
//! git worktree add "$RUNNER_TEMP/base" origin/main
//! CARGO_TARGET_DIR="$RUNNER_TEMP/base-target" \
//!     cargo run --manifest-path "$RUNNER_TEMP/base/Cargo.toml" -p ironlab-ir --bin generate-proto
//! cargo run -p ironlab-ir --bin generate-proto
//! cd target/ironlab-proto
//! buf lint
//! buf breaking --against "$RUNNER_TEMP/base-target/ironlab-proto"
//! ```
//!
//! The comparison is skipped while the base branch has no `generate-proto` binary. The
//! tests `buf_breaking_detects_renumbering` and
//! `buf_breaking_detects_exchanged_numbers_of_fields_of_the_same_type` show that the
//! generated `buf.yaml` makes this comparison fail for the changes it must catch.
//!
//! The buf tests run when `buf` is installed and are skipped with a message otherwise;
//! setting `IRONLAB_REQUIRE_BUF` turns a missing `buf` into a failure, as CI should.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::edits::every_kind_transaction;
use common::{OPTIONAL_IN_IR, float_bits, kitchen_sink_figure, special_values_figure};
use ironlab_ir::*;
use prost::Message;
use prost_reflect::{
    DescriptorPool, DynamicMessage, Kind, MessageDescriptor, ReflectMessage, Value,
};

/// The modules of the IR whose types appear on the wire, each of which has one file.
const MODULES: [&str; 12] = [
    "artist",
    "axes",
    "colour_scale",
    "data",
    "edit",
    "figure",
    "layout",
    "legend",
    "link",
    "panel",
    "style",
    "text",
];

/// Resolves imports from the generated files held in memory.
struct GeneratedFiles(BTreeMap<String, String>);

impl protox::file::FileResolver for GeneratedFiles {
    fn open_file(&self, name: &str) -> Result<protox::file::File, protox::Error> {
        match self.0.get(name) {
            Some(source) => protox::file::File::from_source(name, source),
            None => Err(protox::Error::file_not_found(name)),
        }
    }
}

/// Returns the generated files keyed by their path, with `/` separators.
fn generated_files() -> BTreeMap<String, String> {
    proto_files()
        .into_iter()
        .map(|(path, text)| {
            let name = path
                .iter()
                .map(|part| part.to_str().expect("generated paths are UTF-8"))
                .collect::<Vec<_>>()
                .join("/");
            (name, text)
        })
        .collect()
}

/// Compiles the given files with `protox`, resolving imports only among those files.
fn try_compile(files: BTreeMap<String, String>) -> Result<DescriptorPool, protox::Error> {
    let names: Vec<String> = files.keys().cloned().collect();
    let mut compiler = protox::Compiler::with_file_resolver(GeneratedFiles(files));
    compiler.open_files(&names)?;
    Ok(compiler.descriptor_pool())
}

/// Compiles the generated files with `protox`, resolving imports only among the
/// generated files themselves.
fn compile() -> DescriptorPool {
    try_compile(generated_files())
        .unwrap_or_else(|e| panic!("generated .proto files do not compile: {e:?}"))
}

/// Returns the generated files with the given replacements applied to one file, each of
/// which must match exactly once, so that a change to the schema cannot silently turn
/// a mutation into no change.
fn mutated(path: &str, replacements: &[(&str, &str)]) -> BTreeMap<String, String> {
    let mut files = generated_files();
    let text = files
        .get_mut(path)
        .unwrap_or_else(|| panic!("{path} is not generated"));
    for (from, to) in replacements {
        assert_eq!(
            text.matches(from).count(),
            1,
            "{path} must contain {from:?} exactly once"
        );
        *text = text.replacen(from, to, 1);
    }
    files
}

/// Returns the descriptor of the root message.
fn figure_descriptor(pool: &DescriptorPool) -> MessageDescriptor {
    pool.get_message_by_name("ironlab.ir.v0.Figure")
        .expect("the package declares Figure")
}

/// Returns the descriptor of the root message of a transaction.
fn transaction_descriptor(pool: &DescriptorPool) -> MessageDescriptor {
    pool.get_message_by_name("ironlab.ir.v0.Transaction")
        .expect("the package declares Transaction")
}

/// Collects the full names of every message and enum reachable from a message through
/// its fields, excluding synthetic map entry messages.
fn reachable_types(message: &MessageDescriptor, seen: &mut BTreeSet<String>) {
    if !message.is_map_entry() && !seen.insert(message.full_name().to_owned()) {
        return;
    }
    for field in message.fields() {
        match field.kind() {
            Kind::Message(inner) => reachable_types(&inner, seen),
            Kind::Enum(inner) => {
                seen.insert(inner.full_name().to_owned());
            }
            _ => {}
        }
    }
}

/// Converts an upper camel case name to upper snake case, independently of the
/// generator's own conversion.
fn upper_snake(name: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = name.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        let boundary = i > 0
            && c.is_ascii_uppercase()
            && (chars[i - 1].is_ascii_lowercase()
                || chars[i - 1].is_ascii_digit()
                || chars.get(i + 1).is_some_and(char::is_ascii_lowercase)
                    && chars[i - 1].is_ascii_uppercase());
        if boundary {
            out.push('_');
        }
        out.push(c.to_ascii_uppercase());
    }
    out
}

// ---------------------------------------------------------------------------------
// Compilation and layout
// ---------------------------------------------------------------------------------

// Why: the generated files are the contract offered to other languages, so they must
// compile with a standard protobuf compiler using only each other as imports, in package
// `ironlab.ir.v0`, with each file in the directory that its package names.
#[test]
fn generated_files_compile_in_one_package_with_resolvable_imports() {
    let pool = compile();
    let files = generated_files();
    assert_eq!(pool.files().len(), files.len());
    for file in pool.files() {
        assert_eq!(file.package_name(), "ironlab.ir.v0", "{}", file.name());
        assert!(
            Path::new(file.name()).starts_with("ironlab/ir/v0"),
            "{} is not in the package directory",
            file.name()
        );
        for dependency in file.dependencies() {
            assert!(
                files.contains_key(dependency.name()),
                "{} imports {}, which is not generated",
                file.name(),
                dependency.name()
            );
        }
    }
}

// Why: files mirror the IR's modules, so that a reader of the schema finds a type where
// the Rust source declares it and a change to one module touches one file.
#[test]
fn there_is_one_file_per_module() {
    let names: BTreeSet<String> = generated_files().into_keys().collect();
    let expected: BTreeSet<String> = MODULES
        .iter()
        .map(|module| format!("ironlab/ir/v0/{module}.proto"))
        .collect();
    assert_eq!(names, expected);
}

// Why: every wire type must be declared in exactly one file, and every declared type
// must be part of a figure or of a transaction, so that the generated schema neither
// duplicates a type nor carries a type that the encoder never writes (a sign of a type
// left out of the tree of `Figure` or `Transaction`, or of a stale declaration).
#[test]
fn every_wire_type_is_declared_in_exactly_one_file_and_reachable_from_a_root() {
    let pool = compile();
    let mut declared: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for file in pool.files() {
        let names = file
            .messages()
            .map(|m| m.full_name().to_owned())
            .chain(file.enums().map(|e| e.full_name().to_owned()));
        for name in names {
            declared
                .entry(name)
                .or_default()
                .push(file.name().to_owned());
        }
    }
    for (name, files) in &declared {
        assert_eq!(files.len(), 1, "{name} is declared in {files:?}");
    }
    for module in MODULES {
        let path = format!("ironlab/ir/v0/{module}.proto");
        assert!(
            declared.values().any(|files| files[0] == path),
            "{path} declares no types"
        );
    }

    let mut reachable = BTreeSet::new();
    reachable_types(&figure_descriptor(&pool), &mut reachable);
    reachable_types(&transaction_descriptor(&pool), &mut reachable);
    let declared: BTreeSet<String> = declared.into_keys().collect();
    assert_eq!(
        declared.difference(&reachable).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "declared types that no figure or transaction can contain"
    );
}

// Why: the Rust compiler and `prost` reject duplicate field numbers and duplicate Rust
// names, but the Protocol Buffers name of a oneof variant is only a string in the
// schema description, so a declaration can give it the name of another field. The
// compilation test above must therefore reject a duplicate number or name in a message;
// this test shows that it does, by compiling generated files altered in those ways.
#[test]
fn the_schema_compiler_rejects_duplicate_numbers_and_names() {
    let cases = [
        (
            "a field number used twice in a message",
            "ironlab/ir/v0/figure.proto",
            (
                "optional double height_mm = 2;",
                "optional double height_mm = 1;",
            ),
        ),
        (
            "a field name used twice in a message",
            "ironlab/ir/v0/figure.proto",
            (
                "optional double height_mm = 2;",
                "optional double width_mm = 2;",
            ),
        ),
        (
            "a oneof variant named like another variant",
            "ironlab/ir/v0/artist.proto",
            ("Surface surface = 5;", "Surface series = 5;"),
        ),
        (
            "a oneof variant named like its oneof",
            "ironlab/ir/v0/artist.proto",
            ("Surface surface = 5;", "Surface kind = 5;"),
        ),
        (
            "an enum number used twice",
            "ironlab/ir/v0/link.proto",
            ("DIMENSION_Z = 3;", "DIMENSION_Z = 2;"),
        ),
    ];
    for (case, path, replacement) in cases {
        assert!(
            try_compile(mutated(path, &[replacement])).is_err(),
            "{case} was accepted"
        );
    }
}

// Why: the generated files are read by people writing clients in other languages, who
// have no access to the Rust source; every message, enum, enum value, oneof and field
// must carry the explanation from its Rust declaration as a leading comment, which
// protoc plugins copy into generated code.
#[test]
fn every_declaration_in_the_generated_files_has_a_leading_comment() {
    let mut undocumented = Vec::new();
    for (path, text) in generated_files() {
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        for (i, line) in lines.iter().enumerate() {
            let is_type = line.starts_with("message ")
                || line.starts_with("enum ")
                || line.starts_with("oneof ");
            let is_member = line.ends_with(';')
                && line.contains(" = ")
                && !line.starts_with("syntax ")
                && !line.starts_with("//");
            if (is_type || is_member) && (i == 0 || !lines[i - 1].starts_with("//")) {
                undocumented.push(format!("{path}:{}: {line}", i + 1));
            }
        }
    }
    assert!(
        undocumented.is_empty(),
        "declarations without a leading comment:\n{}",
        undocumented.join("\n")
    );
}

// ---------------------------------------------------------------------------------
// buf lint and buf breaking
// ---------------------------------------------------------------------------------

/// Returns whether `buf` can be run. When it cannot, the calling test is skipped with a
/// message, unless `IRONLAB_REQUIRE_BUF` is set, in which case it fails.
fn buf_available(test: &str) -> bool {
    let runs = Command::new("buf")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success());
    if !runs {
        assert!(
            std::env::var_os("IRONLAB_REQUIRE_BUF").is_none(),
            "IRONLAB_REQUIRE_BUF is set, but `buf --version` cannot be run"
        );
        eprintln!(
            "skipping {test}: buf is not installed (set IRONLAB_REQUIRE_BUF to fail instead)"
        );
    }
    runs
}

/// Writes the given files and the generated `buf.yaml` into a fresh directory named
/// `name` under Cargo's temporary directory for integration tests, as
/// `generate-proto` writes them, and returns the directory.
fn write_buf_module(name: &str, files: &BTreeMap<String, String>) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("ironlab-proto")
        .join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("remove the previous module");
    }
    let buf_yaml = ("buf.yaml".to_owned(), wire::BUF_YAML.to_owned());
    for (path, text) in files.iter().chain([(&buf_yaml.0, &buf_yaml.1)]) {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().expect("files lie in the module"))
            .expect("create the module directories");
        std::fs::write(&path, text).expect("write a module file");
    }
    dir
}

/// Runs `buf` with the given arguments in a module directory.
fn run_buf(dir: &Path, args: &[&str]) -> Output {
    Command::new("buf")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("buf runs")
}

/// Formats the output of a `buf` run for an assertion message.
fn describe(output: &Output) -> String {
    format!(
        "exit status {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// Runs `buf breaking` on a module holding `files` against a module holding the
/// unaltered generated files.
fn buf_breaking_against_generated(name: &str, files: &BTreeMap<String, String>) -> Output {
    let baseline = write_buf_module(&format!("{name}-baseline"), &generated_files());
    let candidate = write_buf_module(name, files);
    run_buf(
        &candidate,
        &[
            "breaking",
            "--against",
            baseline.to_str().expect("temporary paths are UTF-8"),
        ],
    )
}

// Why: the generated files must satisfy buf's standard lint rules (naming, enum zero
// values, package layout, comments aside), which are the conventions that other
// languages' code generators and reviewers expect; the generated `buf.yaml` excepts
// only the `v0` package version, which is a documented decision.
#[test]
fn generated_files_pass_buf_lint() {
    if !buf_available("generated_files_pass_buf_lint") {
        return;
    }
    let dir = write_buf_module("lint", &generated_files());
    let output = run_buf(&dir, &["lint"]);
    assert!(
        output.status.success(),
        "buf lint failed: {}",
        describe(&output)
    );
}

// Why: CI compares the schema of a pull request with that of the base branch using the
// generated `buf.yaml`, and that comparison is the guard that keeps old `.fig` files and
// deployed clients readable. It must pass for an unchanged schema and fail when a field,
// an enum value or a oneof variant is renumbered, each of which silently changes the
// meaning of existing bytes.
#[test]
fn buf_breaking_detects_renumbering() {
    if !buf_available("buf_breaking_detects_renumbering") {
        return;
    }
    let unchanged = buf_breaking_against_generated("unchanged", &generated_files());
    assert!(
        unchanged.status.success(),
        "an unchanged schema is reported as breaking: {}",
        describe(&unchanged)
    );

    let cases = [
        (
            "renumbered-field",
            "ironlab/ir/v0/figure.proto",
            (
                "optional double width_mm = 1;",
                "optional double width_mm = 3;",
            ),
        ),
        (
            "renumbered-enum-value",
            "ironlab/ir/v0/link.proto",
            ("DIMENSION_Z = 3;", "DIMENSION_Z = 4;"),
        ),
        (
            "renumbered-oneof-variant",
            "ironlab/ir/v0/axes.proto",
            ("LimitsManual manual = 2;", "LimitsManual manual = 3;"),
        ),
    ];
    for (name, path, replacement) in cases {
        let output = buf_breaking_against_generated(name, &mutated(path, &[replacement]));
        assert!(
            !output.status.success(),
            "{name} is not reported as breaking: {}",
            describe(&output)
        );
    }
}

// Why: exchanging the numbers of two fields of the same type (the minimum and maximum
// of a range, or the x and y data of a line) keeps every number and type in the schema,
// so buf's `WIRE` rules accept it, yet every existing file then decodes with the two
// values exchanged. The generated `buf.yaml` must use rules that also compare field
// names (`WIRE_JSON` or stricter; it uses `PACKAGE`, which also keeps generated client
// code compiling) so that CI reports the exchange.
#[test]
fn buf_breaking_detects_exchanged_numbers_of_fields_of_the_same_type() {
    if !buf_available("buf_breaking_detects_exchanged_numbers_of_fields_of_the_same_type") {
        return;
    }
    let files = mutated(
        "ironlab/ir/v0/axes.proto",
        &[
            ("optional double min = 1;", "optional double min = 2;"),
            ("optional double max = 2;", "optional double max = 1;"),
        ],
    );
    let output = buf_breaking_against_generated("exchanged-min-max", &files);
    assert!(
        !output.status.success(),
        "exchanging the numbers of LimitsManual.min and max is not reported as breaking: {}",
        describe(&output)
    );
}

// ---------------------------------------------------------------------------------
// Conventions
// ---------------------------------------------------------------------------------

// Why: readers check compatibility by decoding field 1 alone, in every version of the
// schema, so it must remain the string `schema_version`.
#[test]
fn field_one_of_figure_is_the_schema_version_string() {
    let pool = compile();
    let field = figure_descriptor(&pool)
        .get_field(1)
        .expect("Figure has field 1");
    assert_eq!(field.name(), "schema_version");
    assert_eq!(field.kind(), Kind::String);
    assert!(!field.is_list());
}

// Why: a reader in another language finds an array's values in the payload that its
// element names, so the generated schema must declare the element as an enum field of
// the array message, whose values carry the wire names that such readers use, and the
// byte payload as a `bytes` field (one byte per value, which is the point of the
// element type), each at the number that the decoder reads, beside the packed doubles
// of a float array.
#[test]
fn the_array_message_declares_its_element_and_byte_payload() {
    let pool = compile();
    let array = pool
        .get_message_by_name("ironlab.ir.v0.NdArray")
        .expect("the package declares NdArray");

    let values = array.get_field(2).expect("NdArray has field 2");
    assert_eq!(values.name(), "values");
    assert_eq!(values.kind(), Kind::Double);
    assert!(values.is_list());

    let element = array.get_field(3).expect("NdArray has field 3");
    assert_eq!(element.name(), "element");
    assert!(
        matches!(element.kind(), Kind::Enum(e) if e.name() == "NdArrayElement"),
        "{:?}",
        element.kind()
    );
    assert!(!element.is_list());

    let payload = array.get_field(4).expect("NdArray has field 4");
    assert_eq!(payload.name(), "u8_values");
    assert_eq!(payload.kind(), Kind::Bytes);
    assert!(!payload.is_list());

    let element_type = pool
        .get_enum_by_name("ironlab.ir.v0.NdArrayElement")
        .expect("the package declares NdArrayElement");
    let names: BTreeMap<i32, String> = element_type
        .values()
        .map(|value| (value.number(), value.name().to_owned()))
        .collect();
    assert_eq!(
        names,
        BTreeMap::from([
            (0, "ND_ARRAY_ELEMENT_UNSPECIFIED".to_owned()),
            (1, "ND_ARRAY_ELEMENT_F64".to_owned()),
            (2, "ND_ARRAY_ELEMENT_U8".to_owned()),
        ])
    );
}

/// Returns the fields of a message of the package as `(number, name, kind)`, in order of
/// number, where the kind of a message or enum field is the name of that type and the
/// kind of a scalar is its Protocol Buffers type name.
fn declared_fields(pool: &DescriptorPool, name: &str) -> Vec<(u32, String, String)> {
    let message = pool
        .get_message_by_name(&format!("ironlab.ir.v0.{name}"))
        .unwrap_or_else(|| panic!("the package declares {name}"));
    let mut fields: Vec<(u32, String, String)> = message
        .fields()
        .map(|field| {
            let kind = match field.kind() {
                Kind::Message(inner) => inner.name().to_owned(),
                Kind::Enum(inner) => inner.name().to_owned(),
                scalar => format!("{scalar:?}").to_lowercase(),
            };
            (field.number(), field.name().to_owned(), kind)
        })
        .collect();
    fields.sort();
    fields
}

// Why: the messages of the image kinds, and their variants of `Artist.kind` and
// `Value.kind`, are the part of the schema that clients in other languages will write
// from the day the files are generated, and `buf breaking` against `main` cannot check
// a number that `main` does not have; the schema must declare exactly the agreed fields
// at the agreed numbers, continuing the numbering of the two oneofs after the last
// existing variant so that no existing number changes meaning, with every tagged value
// read through a oneof named `kind` like the rest.
#[test]
fn the_image_messages_declare_the_agreed_fields_at_the_agreed_numbers() {
    let pool = compile();
    let expect = |name: &str, fields: &[(u32, &str, &str)]| {
        let expected: Vec<(u32, String, String)> = fields
            .iter()
            .map(|(number, field, kind)| (*number, (*field).to_owned(), (*kind).to_owned()))
            .collect();
        assert_eq!(declared_fields(&pool, name), expected, "{name}");
    };
    expect(
        "Image",
        &[
            (1, "id", "uint64"),
            (3, "visible", "bool"),
            (4, "pixels", "uint64"),
            (5, "placement", "ImagePlacement"),
            (6, "opacity", "double"),
            (7, "label", "Label"),
        ],
    );
    // The scalar image replaced the colour-indexed and colour-mapped images, whose
    // policies moved to the colour scale it names.
    expect(
        "ScalarImage",
        &[
            (1, "id", "uint64"),
            (3, "visible", "bool"),
            (4, "values", "uint64"),
            (5, "colour_scale", "uint64"),
            (6, "placement", "ImagePlacement"),
            (7, "alpha", "uint64"),
            (8, "opacity", "double"),
            (9, "label", "Label"),
        ],
    );
    expect(
        "ImagePlacement",
        &[
            (1, "plane", "ImagePlane"),
            (2, "columns", "PixelRange"),
            (3, "rows", "PixelRange"),
        ],
    );
    expect(
        "PixelRange",
        &[(1, "first", "double"), (2, "last", "double")],
    );
    expect(
        "ImagePlane",
        &[
            (1, "xy", "ImagePlaneXy"),
            (2, "xz", "ImagePlaneXz"),
            (3, "yz", "ImagePlaneYz"),
        ],
    );
    expect("ImagePlaneXy", &[(1, "z", "double")]);
    expect("ImagePlaneXz", &[(1, "y", "double")]);
    expect("ImagePlaneYz", &[(1, "x", "double")]);
    expect(
        "OutOfRange",
        &[
            (1, "strict", "OutOfRangeStrict"),
            (2, "transparent", "OutOfRangeTransparent"),
            (3, "clamp", "OutOfRangeClamp"),
            (4, "rgba", "OutOfRangeRgba"),
        ],
    );
    expect("OutOfRangeStrict", &[]);
    expect("OutOfRangeTransparent", &[]);
    expect("OutOfRangeClamp", &[]);
    expect("OutOfRangeRgba", &[(1, "colour", "Colour")]);
    for (wrapper, inner) in [
        ("ValueImagePlacement", "ImagePlacement"),
        ("ValuePixelRange", "PixelRange"),
        ("ValueImagePlane", "ImagePlane"),
        ("ValueOutOfRange", "OutOfRange"),
    ] {
        expect(wrapper, &[(1, "value", inner)]);
    }

    let artist = declared_fields(&pool, "Artist");
    for (number, field, kind) in [(6, "image", "Image"), (9, "scalar_image", "ScalarImage")] {
        assert!(
            artist.contains(&(number, field.to_owned(), kind.to_owned())),
            "Artist lacks {field} = {number} of {kind}: {artist:?}"
        );
    }
    // The numbers of the replaced image kinds are never reused with another meaning.
    assert!(
        artist
            .iter()
            .all(|(number, ..)| *number != 7 && *number != 8),
        "{artist:?}"
    );
    let value = declared_fields(&pool, "Value");
    for (number, field, kind) in [
        (37, "image_placement_value", "ValueImagePlacement"),
        (38, "pixel_range_value", "ValuePixelRange"),
        (39, "image_plane_value", "ValueImagePlane"),
        (40, "out_of_range_value", "ValueOutOfRange"),
    ] {
        assert!(
            value.contains(&(number, field.to_owned(), kind.to_owned())),
            "Value lacks {field} = {number} of {kind}: {value:?}"
        );
    }
    for (message, field) in [
        ("Artist", "image"),
        ("Artist", "scalar_image"),
        ("Value", "image_placement_value"),
        ("Value", "out_of_range_value"),
        ("ImagePlane", "xy"),
        ("ImagePlane", "yz"),
        ("OutOfRange", "strict"),
        ("OutOfRange", "rgba"),
    ] {
        let descriptor = pool
            .get_message_by_name(&format!("ironlab.ir.v0.{message}"))
            .expect("the package declares the message");
        let oneof = descriptor
            .get_field_by_name(field)
            .unwrap_or_else(|| panic!("{message} declares {field}"))
            .containing_oneof()
            .map(|oneof| oneof.name().to_owned());
        assert_eq!(oneof.as_deref(), Some("kind"), "{message}.{field}");
    }
}

// Why: clients in other languages read a surface by its field numbers, so the face and the
// edge, which replaced the colours, the edge width and the opacities, must take new numbers
// after the last field, leaving every remaining number with its meaning, and the numbers and
// names they replaced must be reserved so that no later field reuses them. Each alpha and
// each opacity must have presence (`optional`), because an absent opacity means 1 and an
// absent alpha means none, which a reader cannot tell from 0 without it; so must the
// visibility of a line or a fill, whose absence means the default of the part.
#[test]
fn the_surface_message_declares_its_alpha_and_its_face_and_edge_parts() {
    let pool = compile();
    assert_eq!(
        declared_fields(&pool, "Surface"),
        [
            (1, "id", "uint64"),
            (3, "visible", "bool"),
            (4, "grid", "Grid"),
            (5, "z", "uint64"),
            (6, "colour", "uint64"),
            (10, "face_alpha", "uint64"),
            (11, "edge_alpha", "uint64"),
            (14, "colour_scale", "uint64"),
            (15, "face", "FillStyle"),
            (16, "edge", "LineStyle"),
            (17, "label", "Label"),
        ]
        .map(|(number, field, kind)| (number, field.to_owned(), kind.to_owned()))
    );
    for (message, field) in [
        ("Surface", "face_alpha"),
        ("Surface", "edge_alpha"),
        ("LineStyle", "visible"),
        ("LineStyle", "opacity"),
        ("FillStyle", "visible"),
        ("FillStyle", "opacity"),
        ("Image", "opacity"),
        ("ScalarImage", "alpha"),
        ("ScalarImage", "opacity"),
    ] {
        let descriptor = pool
            .get_message_by_name(&format!("ironlab.ir.v0.{message}"))
            .expect("the package declares the message");
        let field = descriptor
            .get_field_by_name(field)
            .unwrap_or_else(|| panic!("{message} declares {field}"));
        assert!(field.supports_presence(), "{message}.{}", field.name());
    }
    assert_reserved(
        &pool,
        "Surface",
        &[7, 8, 9, 12, 13],
        &["edge_width_pt", "face_opacity", "edge_opacity"],
    );
    assert_eq!(
        declared_fields(&pool, "FillStyle"),
        [
            (1, "visible", "bool"),
            (2, "colour", "ColourSpec"),
            (3, "opacity", "double"),
        ]
        .map(|(number, field, kind)| (number, field.to_owned(), kind.to_owned()))
    );
    assert_eq!(
        declared_fields(&pool, "LineStyle"),
        [
            (1, "colour", "ColourSpec"),
            (2, "width_pt", "double"),
            (3, "dash", "DashStyle"),
            (4, "visible", "bool"),
            (5, "opacity", "double"),
        ]
        .map(|(number, field, kind)| (number, field.to_owned(), kind.to_owned()))
    );
}

/// Asserts that a message reserves the given field numbers and names.
fn assert_reserved(pool: &DescriptorPool, message: &str, numbers: &[u32], names: &[&str]) {
    let descriptor = pool
        .get_message_by_name(&format!("ironlab.ir.v0.{message}"))
        .expect("the package declares the message");
    for number in numbers {
        assert!(
            descriptor
                .reserved_ranges()
                .any(|range| range.contains(number)),
            "{message} does not reserve {number}"
        );
    }
    for name in names {
        assert!(
            descriptor
                .reserved_names()
                .any(|reserved| reserved == *name),
            "{message} does not reserve {name}"
        );
    }
}

// Why: clients in other languages read a contour by its field numbers, so its fill, which
// replaced the boolean and the two opacities, must take a new number after the last field,
// leaving every remaining number with its meaning, and the numbers and names it replaced
// must be reserved so that no later field reuses them. A series, stairs, bars and cells keep
// the same rule for the parts that replaced their fills, faces and opacities.
#[test]
fn the_contour_message_declares_its_fill_part_and_reserves_what_it_replaced() {
    let pool = compile();
    assert_eq!(
        declared_fields(&pool, "Contour"),
        [
            (1, "id", "uint64"),
            (3, "visible", "bool"),
            (4, "grid", "Grid"),
            (5, "z", "uint64"),
            (6, "levels", "Levels"),
            (8, "placement", "ContourPlacement"),
            (9, "line", "LineStyle"),
            (12, "colour_scale", "uint64"),
            (13, "fill", "FillStyle"),
            (14, "label", "Label"),
        ]
        .map(|(number, field, kind)| (number, field.to_owned(), kind.to_owned()))
    );
    assert_reserved(
        &pool,
        "Contour",
        &[7, 10, 11],
        &["line_opacity", "fill_opacity"],
    );
    for (message, number, field, kind, reserved, names) in [
        (
            "Series",
            18,
            "fill",
            "FillStyle",
            &[16, 17][..],
            &["fill_opacity"][..],
        ),
        (
            "Stairs",
            12,
            "fill",
            "FillStyle",
            &[8, 9, 10][..],
            &["fill_opacity", "line_opacity"][..],
        ),
        (
            "Bar",
            22,
            "face",
            "FillStyle",
            &[11, 14, 17][..],
            &["face_opacity", "edge_opacity"][..],
        ),
        (
            "Cells",
            15,
            "face",
            "FillStyle",
            &[11, 12, 13][..],
            &["opacity", "face_opacity", "edge_opacity"][..],
        ),
    ] {
        assert!(
            declared_fields(&pool, message).contains(&(number, field.to_owned(), kind.to_owned())),
            "{message} lacks {field} = {number} of {kind}"
        );
        assert_reserved(&pool, message, reserved, names);
    }
    let dash = pool
        .get_enum_by_name("ironlab.ir.v0.DashStyle")
        .expect("the package declares the enum");
    assert!(
        dash.values().all(|value| value.number() != 5),
        "the dash pattern that drew no line is still declared"
    );
}

// Why: clients in other languages read colour scales and scalar images from the schema, so the figure, node and artist oneofs must carry them, every scale reference must have presence (absent means none), and the replaced image kinds and axes colourmap must be gone.
#[test]
fn the_colour_scale_and_scalar_image_messages_are_declared_where_clients_read_them() {
    let pool = compile();
    let has_field = |message: &str, field: &str, kind: &str| {
        declared_fields(&pool, message)
            .iter()
            .any(|(_, name, k)| name == field && k == kind)
    };
    assert!(has_field("Figure", "colour_scales", "ColourScale"));
    assert!(has_field("Node", "colour_scale", "ColourScale"));
    assert!(has_field("Artist", "scalar_image", "ScalarImage"));
    let names = |message: &str| -> BTreeSet<String> {
        declared_fields(&pool, message)
            .into_iter()
            .map(|(_, name, _)| name)
            .collect()
    };
    assert_eq!(
        names("ColourScale"),
        BTreeSet::from(["id", "title", "kind", "non_finite"].map(str::to_owned)),
    );
    assert_eq!(
        names("ColourScaleOutOfRange"),
        BTreeSet::from(["policy", "show_key", "label"].map(str::to_owned)),
    );
    assert_eq!(
        names("ScalarImage"),
        BTreeSet::from(
            [
                "id",
                "label",
                "visible",
                "values",
                "colour_scale",
                "placement",
                "alpha",
                "opacity",
            ]
            .map(str::to_owned)
        ),
    );
    for message in [
        "ContinuousColourScale",
        "DiscreteColourScale",
        "IndexedColourScale",
        "CategoricalColourScale",
        "ColourCategory",
    ] {
        assert!(
            pool.get_message_by_name(&format!("ironlab.ir.v0.{message}"))
                .is_some(),
            "the package declares {message}"
        );
    }
    for message in ["ScalarImage", "Contour", "Surface", "Series"] {
        let descriptor = pool
            .get_message_by_name(&format!("ironlab.ir.v0.{message}"))
            .expect("the package declares the message");
        let field = descriptor
            .get_field_by_name("colour_scale")
            .unwrap_or_else(|| panic!("{message} declares colour_scale"));
        assert_eq!(field.kind(), Kind::Uint64, "{message}.colour_scale");
        assert!(field.supports_presence(), "{message}.colour_scale");
    }
    let levels = pool
        .get_message_by_name("ironlab.ir.v0.Contour")
        .and_then(|contour| contour.get_field_by_name("levels"))
        .expect("Contour declares levels");
    assert!(
        levels.supports_presence(),
        "absent contour levels mean the scale's"
    );
    for gone in ["IndexedImage", "MappedImage"] {
        assert!(
            pool.get_message_by_name(&format!("ironlab.ir.v0.{gone}"))
                .is_none(),
            "{gone} is still declared"
        );
    }
    let axes = names("Axes");
    assert!(
        !axes.contains("colourmap") && !axes.contains("clim"),
        "{axes:?}"
    );
}

// Why: clients in other languages read bars, stairs and cells from the schema from the day
// it is generated, and `buf breaking` against `main` cannot check numbers that `main` does
// not have. The artist oneof must carry the three kinds at the agreed numbers 11, 12 and
// 13, after the last existing variant, inside the oneof named `kind` like the rest. Each
// message must declare a field for every property of its IR type, named as the IR names
// it, because the property paths of the editor are those names; so must the binning
// records. A value that the IR makes optional (the base and binning record of stairs, the
// colour scale, alpha and binning record of cells, the colour data, colour scale and
// binning record of bars, and the ranges and minimum count of a binning record) must have
// presence, because absent means none and a zero would be a different value. The margin
// must have presence too, because its absence decodes to a default, 0.05, that differs from
// proto3's zero. The per-bar colours, the single opacity of cells, and the slot, gap and
// group of bars, which colour data, the opacity of the face, and the width and offset
// replaced, must be gone, with their numbers
// and names reserved so that no later field reuses them with another meaning, and the
// messages of the bar group and its layout must be gone with them. The tagged values must
// be read through a oneof named `kind`, as every other tagged value is.
#[test]
fn the_bar_stairs_and_cells_messages_are_declared_where_clients_read_them() {
    let pool = compile();
    let artist = declared_fields(&pool, "Artist");
    for (number, field, kind) in [
        (11, "bar", "Bar"),
        (12, "stairs", "Stairs"),
        (13, "cells", "Cells"),
    ] {
        assert!(
            artist.contains(&(number, field.to_owned(), kind.to_owned())),
            "Artist lacks {field} = {number} of {kind}: {artist:?}"
        );
    }
    let names = |message: &str| -> BTreeSet<String> {
        declared_fields(&pool, message)
            .into_iter()
            .map(|(_, name, _)| name)
            .collect()
    };
    for (message, fields) in [
        (
            "Bar",
            &[
                "id",
                "label",
                "visible",
                "orientation",
                "positions",
                "values",
                "base",
                "width",
                "offset",
                "face",
                "colour",
                "colour_scale",
                "edge",
                "margin",
                "binning",
            ][..],
        ),
        (
            "Stairs",
            &[
                "id",
                "label",
                "visible",
                "orientation",
                "data",
                "base",
                "line",
                "fill",
                "binning",
            ][..],
        ),
        (
            "Cells",
            &[
                "id",
                "label",
                "visible",
                "values",
                "columns",
                "rows",
                "gap",
                "edge",
                "colour_scale",
                "alpha",
                "face",
                "binning",
            ][..],
        ),
        (
            "Binning",
            &[
                "bins",
                "range",
                "normalisation",
                "total",
                "excluded_non_finite",
                "excluded_out_of_range",
                "edges",
            ][..],
        ),
        (
            "Binning2d",
            &[
                "x_bins",
                "y_bins",
                "x_range",
                "y_range",
                "normalisation",
                "min_count",
                "total",
                "excluded_non_finite",
                "excluded_out_of_range",
                "x_edges",
                "y_edges",
            ][..],
        ),
        ("CellGap", &["x", "y"][..]),
    ] {
        assert_eq!(
            names(message),
            fields
                .iter()
                .map(|f| (*f).to_owned())
                .collect::<BTreeSet<_>>(),
            "{message}"
        );
    }
    for (message, field) in [
        ("Bar", "margin"),
        ("Bar", "binning"),
        ("Bar", "colour"),
        ("Bar", "colour_scale"),
        ("Stairs", "base"),
        ("Cells", "colour_scale"),
        ("Cells", "alpha"),
        ("Stairs", "binning"),
        ("Cells", "binning"),
        ("Binning", "range"),
        ("Binning", "total"),
        ("Binning", "edges"),
        ("Binning2d", "x_edges"),
        ("Binning2d", "y_edges"),
        ("Binning2d", "x_range"),
        ("Binning2d", "y_range"),
        ("Binning2d", "min_count"),
    ] {
        let descriptor = pool
            .get_message_by_name(&format!("ironlab.ir.v0.{message}"))
            .expect("the package declares the message");
        let field = descriptor
            .get_field_by_name(field)
            .unwrap_or_else(|| panic!("{message} declares {field}"));
        assert!(field.supports_presence(), "{message}.{}", field.name());
    }
    for (message, number, name) in [
        ("Bar", 12, "colours"),
        ("Bar", 8, "slot"),
        ("Bar", 9, "gap"),
        ("Bar", 10, "group"),
        ("Cells", 11, "opacity"),
    ] {
        let descriptor = pool
            .get_message_by_name(&format!("ironlab.ir.v0.{message}"))
            .expect("the package declares the message");
        assert!(
            descriptor
                .reserved_ranges()
                .any(|range| range.contains(&number)),
            "{message} does not reserve {number}"
        );
        assert!(
            descriptor.reserved_names().any(|reserved| reserved == name),
            "{message} does not reserve {name}"
        );
    }
    for gone in ["BarGroup", "BarLayout", "BarSlot", "BarBase"] {
        assert!(
            pool.get_message_by_name(&format!("ironlab.ir.v0.{gone}"))
                .is_none()
                && pool
                    .get_enum_by_name(&format!("ironlab.ir.v0.{gone}"))
                    .is_none(),
            "{gone} is still declared"
        );
    }
    for message in [
        "PerBar",
        "BarWidth",
        "BarOffset",
        "Bins",
        "StairsData",
        "CellEdges",
    ] {
        let descriptor = pool
            .get_message_by_name(&format!("ironlab.ir.v0.{message}"))
            .unwrap_or_else(|| panic!("the package declares {message}"));
        assert!(
            descriptor
                .oneofs()
                .any(|oneof| !oneof.is_synthetic() && oneof.name() == "kind"),
            "{message} is not read through a oneof named kind"
        );
    }
}

// Why: clients in other languages read an axis by its field numbers, so the line, the tick
// marks, the tick labels and the grid lines, which replaced the grid flag, the tick labels
// that had a kind of their own and the angle of the tick labels, must take new numbers after
// the last field, leaving every remaining number with its meaning, and the numbers they
// replaced must be reserved so that no later field reuses them. Every visibility and the
// angle must have presence, because an absent visibility must mean the default of the part
// (visible, or hidden for grid lines) and an absent angle must mean 0, neither of which a
// reader could tell from proto3's zero for a field without presence. The side is an
// enumeration, whose zero is "unspecified" and is read as the low side, so it needs no
// presence.
#[test]
fn the_axis_message_declares_its_parts_after_its_existing_fields_and_reserves_what_they_replaced() {
    let pool = compile();
    assert_eq!(
        declared_fields(&pool, "Axis"),
        [
            (2, "scale", "Scale"),
            (3, "limits", "Limits"),
            (5, "reverse", "bool"),
            (6, "ticks", "Ticks"),
            (8, "visible", "bool"),
            (10, "side", "AxisSide"),
            (11, "line", "AxisLine"),
            (12, "tick_marks", "TickMarks"),
            (13, "tick_labels", "TickLabels"),
            (14, "grid", "GridLines"),
            (15, "label", "Label"),
        ]
        .map(|(number, field, kind)| (number, field.to_owned(), kind.to_owned()))
    );
    assert_reserved(&pool, "Axis", &[1, 4, 7, 9], &["tick_label_angle"]);
    assert_eq!(
        declared_fields(&pool, "TickLabels"),
        [
            (1, "visible", "bool"),
            (2, "text", "TickLabelText"),
            (3, "angle_deg", "double"),
        ]
        .map(|(number, field, kind)| (number, field.to_owned(), kind.to_owned()))
    );
    for (message, field) in [
        ("Axis", "visible"),
        ("AxisLine", "visible"),
        ("TickMarks", "visible"),
        ("TickLabels", "visible"),
        ("TickLabels", "angle_deg"),
        ("GridLines", "visible"),
    ] {
        let descriptor = pool
            .get_message_by_name(&format!("ironlab.ir.v0.{message}"))
            .unwrap_or_else(|| panic!("the package declares {message}"));
        let field = descriptor
            .get_field_by_name(field)
            .unwrap_or_else(|| panic!("{message} declares {field}"));
        assert!(field.supports_presence(), "{message}.{}", field.name());
    }
    // The tick labels of a colour scale changed with those of an axis, so each kind of scale
    // reserves the number its tick labels had.
    for (message, number, reserved) in [
        ("ContinuousColourScale", 8, 7),
        ("DiscreteColourScale", 8, 7),
        ("IndexedColourScale", 5, 4),
    ] {
        assert!(
            declared_fields(&pool, message).contains(&(
                number,
                "tick_labels".to_owned(),
                "TickLabels".to_owned()
            )),
            "{message}"
        );
        assert_reserved(&pool, message, &[reserved], &[]);
    }
    assert_reserved(&pool, "Value", &[48], &[]);
}

// Why: proto3 decodes an absent enum as its zero value, so the zero value must mean
// "unspecified" rather than a real choice, and enum values share the package's
// namespace, so each must carry its enum's name (as the buf STANDARD rules require).
#[test]
fn every_enum_has_an_unspecified_zero_value_and_prefixed_values() {
    let pool = compile();
    let enums: Vec<_> = pool.all_enums().collect();
    assert!(!enums.is_empty());
    for descriptor in enums {
        let prefix = upper_snake(descriptor.name());
        let zero = descriptor
            .get_value(0)
            .unwrap_or_else(|| panic!("{} has no zero value", descriptor.name()));
        assert_eq!(zero.name(), format!("{prefix}_UNSPECIFIED"));
        for value in descriptor.values() {
            assert!(
                value.name().starts_with(&format!("{prefix}_")),
                "{} is not prefixed with {prefix}_",
                value.name()
            );
        }
    }
}

// Why: singular numeric and boolean fields must have explicit presence, so that a
// written zero (or negative zero) is distinguished from an absent value and reloads as
// itself; colour components are the documented exception.
#[test]
fn singular_numeric_and_boolean_fields_have_presence_except_colour_components() {
    let pool = compile();
    for message in pool.all_messages() {
        if message.is_map_entry() || message.name() == "Colour" {
            continue;
        }
        for field in message.fields() {
            // Every scalar kind other than a string or bytes is numeric or boolean.
            let numeric_or_bool = !matches!(
                field.kind(),
                Kind::String | Kind::Bytes | Kind::Message(_) | Kind::Enum(_)
            );
            if numeric_or_bool && !field.is_list() {
                assert!(
                    field.supports_presence(),
                    "{} has no presence",
                    field.full_name()
                );
            }
        }
    }
}

/// Reports every oneof that is unset, every enum that is unspecified, and every field with
/// presence that is absent although it is not one of the `optional` fields, in a dynamic
/// message and its descendants.
fn check_explicit(
    message: &DynamicMessage,
    path: &str,
    optional: &[&str],
    problems: &mut Vec<String>,
) {
    let descriptor = message.descriptor();
    for oneof in descriptor.oneofs().filter(|o| !o.is_synthetic()) {
        if !oneof.fields().any(|f| message.has_field(&f)) {
            problems.push(format!("{path}: oneof {} is unset", oneof.name()));
        }
    }
    for field in descriptor.fields() {
        let name = field.full_name();
        let is_optional = optional.contains(&name);
        let in_oneof = field.containing_oneof().is_some_and(|o| !o.is_synthetic());
        if field.supports_presence() && !in_oneof && !is_optional && !message.has_field(&field) {
            problems.push(format!("{path}.{}: absent", field.name()));
        }
        if let Kind::Enum(_) = field.kind()
            && let Value::EnumNumber(0) = *message.get_field(&field)
        {
            problems.push(format!("{path}.{}: unspecified", field.name()));
        }
        match &*message.get_field(&field) {
            Value::Message(inner) if message.has_field(&field) => {
                check_explicit(
                    inner,
                    &format!("{path}.{}", field.name()),
                    optional,
                    problems,
                );
            }
            Value::List(items) => {
                for (i, item) in items.iter().enumerate() {
                    if let Value::Message(inner) = item {
                        let at = format!("{path}.{}[{i}]", field.name());
                        check_explicit(inner, &at, optional, problems);
                    }
                }
            }
            Value::Map(entries) => {
                for (key, item) in entries {
                    if let Value::Message(inner) = item {
                        let at = format!("{path}.{}[{key:?}]", field.name());
                        check_explicit(inner, &at, optional, problems);
                    }
                }
            }
            _ => {}
        }
    }
}

// Why: readers in other languages do not know the IR's context-dependent defaults, so
// IronLAB must write every value explicitly: every enum specified, every oneof set, and
// every field with presence set unless the IR value is itself absent (an optional title,
// axis label, legend, artist label, data array name or coordinate array).
#[test]
fn the_encoder_writes_every_value_explicitly() {
    let pool = compile();
    let bytes = kitchen_sink_figure().to_protobuf();
    let message = DynamicMessage::decode(figure_descriptor(&pool), bytes.as_slice())
        .expect("the generated schema decodes the encoder's output");
    let mut problems = Vec::new();
    check_explicit(&message, "Figure", &OPTIONAL_IN_IR, &mut problems);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

// Why: a transaction is read by clients in other languages with no context from which to
// take a default, so the encoder must write every value of every edit explicitly; only
// the index of an insertion or a move and the window of an append may be absent, because
// their absence means "append" and "keep everything".
#[test]
fn the_encoder_writes_every_value_of_a_transaction_explicitly() {
    let optional: Vec<&str> = OPTIONAL_IN_IR
        .into_iter()
        .chain([
            "ironlab.ir.v0.EditInsert.index",
            "ironlab.ir.v0.EditMove.index",
            "ironlab.ir.v0.EditAppendData.retain",
        ])
        .collect();
    let pool = compile();
    let bytes = every_kind_transaction().to_protobuf();
    let message = DynamicMessage::decode(transaction_descriptor(&pool), bytes.as_slice())
        .expect("the generated schema decodes the encoder's output");
    let mut problems = Vec::new();
    check_explicit(&message, "Transaction", &optional, &mut problems);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

// ---------------------------------------------------------------------------------
// Agreement between the generated schema and the encoder
// ---------------------------------------------------------------------------------

/// Returns the paths of every unknown field in a dynamic message and its descendants.
fn unknown_field_paths(message: &DynamicMessage, path: &str) -> Vec<String> {
    let mut paths: Vec<String> = message
        .unknown_fields()
        .map(|field| format!("{path}#{}", field.number()))
        .collect();
    for (field, value) in message.fields() {
        let at = format!("{path}.{}", field.name());
        match value {
            Value::Message(inner) => paths.extend(unknown_field_paths(inner, &at)),
            Value::List(items) => {
                for (i, item) in items.iter().enumerate() {
                    if let Value::Message(inner) = item {
                        paths.extend(unknown_field_paths(inner, &format!("{at}[{i}]")));
                    }
                }
            }
            Value::Map(entries) => {
                for (key, item) in entries {
                    if let Value::Message(inner) = item {
                        paths.extend(unknown_field_paths(inner, &format!("{at}[{key:?}]")));
                    }
                }
            }
            _ => {}
        }
    }
    paths
}

/// Decodes bytes of a figure with the generated schema through reflection, requires that
/// the schema accounts for every field, and re-encodes the dynamic message.
fn transcode_through_generated_schema(bytes: &[u8]) -> Vec<u8> {
    transcode_message(bytes, figure_descriptor(&compile()))
}

/// Decodes bytes of the given message with the generated schema through reflection,
/// requires that the schema accounts for every field, and re-encodes the dynamic message.
fn transcode_message(bytes: &[u8], descriptor: MessageDescriptor) -> Vec<u8> {
    let root = descriptor.name().to_owned();
    let message = DynamicMessage::decode(descriptor, bytes)
        .expect("the generated schema decodes the encoder's output");
    let unknown = unknown_field_paths(&message, &root);
    assert!(
        unknown.is_empty(),
        "fields written by the encoder but absent from the generated schema: {unknown:?}"
    );
    message.encode_to_vec()
}

// Why: the generated schema and the Rust encoder must describe the same wire format, so
// that a program in another language, using only the `.proto` files, reads and writes
// the figures that IronLAB writes and reads. A generic protobuf implementation decodes
// IronLAB's bytes with the generated descriptors (finding no field that the schema does
// not declare), re-encodes them in its own way, and IronLAB must read back the same
// figure.
#[test]
fn a_generic_implementation_using_the_generated_schema_round_trips_a_figure() {
    let original = kitchen_sink_figure();
    let transcoded = transcode_through_generated_schema(&original.to_protobuf());
    assert_eq!(Figure::from_protobuf(&transcoded).unwrap(), original);
}

// Why: the agreement must extend to the bits of every float, so that the generated
// schema declares each float field with the same width and presence as the encoder (a
// `float` declared where the encoder writes a `double`, or a field without presence,
// would lose bits in another language).
#[test]
fn a_generic_implementation_using_the_generated_schema_preserves_float_bits() {
    let original = special_values_figure();
    let transcoded = transcode_through_generated_schema(&original.to_protobuf());
    let restored = Figure::from_protobuf(&transcoded).unwrap();
    assert_eq!(float_bits(&restored), float_bits(&original));
}

// Why: a client in another language that has only the generated `.proto` files must read
// and write the transactions that IronLAB writes and reads, for every kind of edit and
// every value.
#[test]
fn a_generic_implementation_using_the_generated_schema_round_trips_a_transaction() {
    let original = every_kind_transaction();
    let transcoded = transcode_message(&original.to_protobuf(), transaction_descriptor(&compile()));
    assert_eq!(Transaction::from_protobuf(&transcoded).unwrap(), original);
}
