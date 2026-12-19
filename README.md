# PolyMorph

A behaviour-preserving cross-language application migration engine.

PolyMorph analyses a TypeScript/Node.js program, lowers it into a typed
**Semantic Intermediate Representation (SIR)**, and generates equivalent Go —
then verifies that the generated program behaves like the original.

The initial direction is TypeScript/Node.js → Go. The architecture is designed
so additional source and target languages can be added later without
redesigning the core.

## What works today (functional foundation)

End-to-end pipeline for a small TypeScript subset:

1. **Parse** TypeScript with `oxc_parser` (Rust).
2. **Lower** the AST into the typed SIR (`src/sir.rs`, `src/lower.rs`).
3. **Generate** stdlib-only Go from the SIR (`src/codegen.rs`).
4. **Compile and run** the generated Go, run the original TypeScript with
   Node, feed both the same JSON inputs, and compare outputs
   (`src/runner.rs`).

Supported subset:

- Top-level non-exported function declarations
- Parameters with type annotations and return types
- `let` / `const` and reassignment
- Primitive types: `number`, `string`, `boolean`, `void`
- Arrays and array indexing
- Arithmetic, comparison and logical expressions
- `if` / `else` and block statements
- `for...of` over arrays
- `return`
- Nested expressions and function calls

Deliberately rejected with a clear error (semantic gap reporting seed):

- `export` declarations, `async`, generators, `declare`
- Classes, generics, decorators, Promises, closures, external packages
- Top-level variables and non-function top-level statements

## How it works

    TypeScript source
        │  oxc_parser
        ▼
    TypeScript AST
        │  lower.rs
        ▼
    SIR (typed, language-independent)
        │  codegen.rs
        ▼
    Go source (stdlib only)
        │  go build
        ▼
    Generated Go program ──┐
                            ├─ same JSON inputs ─► compare outputs
    Original TS via Node ──┘

## Requirements

- Rust + Cargo
- Node.js (native TypeScript execution; no tsx needed)
- Go (stdlib only; no Go modules required)

## Usage

    cargo run -- <file.ts>

Runs the differential check on the file, using the first top-level function as
the entry point. Inputs default to `[[2,3],[10,20]]`; override with the
`POLYMORPH_CALLS` environment variable:

    POLYMORPH_CALLS='[[1,2],[3,4]]' cargo run -- test_add.ts

Example output:

    TS: [5,30]
    Go: [5,30]
    MATCH ✓

## Project status

This is a functional starting point: a real parse → SIR → Go → compile → run →
compare loop for the supported subset, with an explicit entry-point contract
and clear rejection of unsupported constructs.

The full migration engine described below is **planned development work, not
yet implemented**.

## Roadmap

### Milestone 1 — broader TypeScript subset
- Classes and interfaces, generics, optional/union types.
- `while`, `for`, `switch`, more array methods.
- Test corpus of reference programs; every program compiled and diff-checked.

### Milestone 2 — semantic gap detection and reporting
- Structured report: translated / unresolved / unsafe transformations.
- Typed diagnostics with source spans instead of plain errors.

### Milestone 3 — async and error semantics
- Promises / async-await → goroutines with cancellation.
- Exception/error-propagation equivalence.

### Milestone 4 — behavioural equivalence verifier
- Generated test cases, property-based inputs, runtime tracing.
- State-transition and side-effect comparison; reproducible failure cases.

### Milestone 5 — incremental module migration
- Translate individual modules while the rest stays in the original language.
- Compatibility boundaries/interfaces between original and migrated modules.

### Milestone 6 — additional language pairs
- Go → Rust, Python → Go/Rust on the same SIR.
