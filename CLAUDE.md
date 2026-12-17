# IronLAB rules

## Working with Git

Conventions for branching, commits and versioning, pull requests and github issues can be found in docs/conventions. Read the relevant document(s) before doing any `git` or `gh` operation and ensure the operation conforms to conventions.

### Committing and PRs

When making commits in git, NEVER attribute Claude (yourself) as a contributor. Reasons:
1. A contributor is a human who takes responsibility for the code; LLMs (you) cannot do this.
2. We (the Open-Source community) built the code that was used to train Claude (you), and never got any credit or compensation for that. Not attributing Anthropic/Claude to our outputs is consistent with Anthropic's own practice.

When creating pull requests in PRs, do not add "prepared by Claude" or similar, for the same reasons.

## Documentation

### Style

All documentation and ADRs must be written in the following style:
 - full, gramatically correct English (not terminated shortened statements or "ai-speak")
 - semantically full sentences and paragraphs (precise language covering the full explanation, nothing assumed)
 - semantically unambiguous
 - concise (no fluff - keep sentences to the point and powerful)

### Spelling and names

Use British English in everything the project controls: code identifiers, file names, JSON and Protocol Buffers names, property paths, the facade and the documentation (for example `colour`, `centre`, `grey`, `normalise`). Quote names that belong to other software as that software spells them, such as egui's `Color32`, CSS properties and matplotlib's `colorbar`. Name the unit of a physical measurement (`_pt`, `_mm`, `_deg`), and do not mark arrays with a suffix such as `_data`. [ADR 0035](docs/adrs/0035-naming.md) records these decisions.

### Documentation engine

Use zensical with standard Markdown for all documentation. Cross references are relative Markdown links (for example `[Branching](../conventions/git-branching.md)`), never Obsidian-style `[[wikilinks]]`, because zensical does not resolve them.

After adding or updating any documentation:
- review for sensible places to add/update cross references
- review the documentation structure; does what you've added fit well within the structure or should it be better off elsewhere

### ADRs

Create a chain of architecture decision records within the documentation; do not create ADRs without checking with the user first.

ADRs already committed and pushed to main (ie released) may be superceded, never modified. ADRs not yet committed to main should be modified or replaced rather than superceded (while preparing releases, ADRS may change while experimenting with different approaches; this experimentation might be encapsulated as footnotes in one ADR capturing the final decision; it should not appear as a string of superceded ADRs culminating in the correct one).

## Explanations

If you've been asked by the user to explain something, do it in the documentation style (above), not AI-speak.

## Data structure

Before adding any plot type (or any new entity type), define its core data structure and options first and ask for review. The Rust types in the `ironlab-ir` crate (`crates/ironlab-ir`) are the only definition of the model, as recorded in [ADR 0001](docs/adrs/0001-retained-figure-ir-and-protobuf-wire-format.md); the Protocol Buffers definition and the JSON Schema are generated from those types and never committed. The structure to define and review is therefore the IR type, together with its entry in the [figure schema reference](docs/reference/figure-schema.md).

## Development Cycle

Before starting any new piece of work, run `cargo sweep --time 7` from the repository root. This deletes build artifacts in `target` that no build has used for seven days, which stops the directory from growing without limit while keeping recent artifacts so that the next build does not start from scratch. If `cargo sweep` is not installed, install it with `cargo install cargo-sweep`.

Use subagents to undertake different stages of the work, and follow a test-driven pattern with these stages:
1. Build tests for the functionality
2. Review tests to determine whether they meaningfully capture intent (rather than mindlessly asserting that something works, ask why are we testing that thing?). Iterate with (1) until tests reflect reality and cover sensible edge cases.
3. Implement, using pre-commit and any other QA tools possible to ensure best practices
4. Where integration tests aren't possible, drive the program to ensure satisfactory output
5. Commit to a new branch and open a PR.
