
# General Rust Rules
  - Use `edition = "2024"` unless you have a documented MSRV or compatibility reason.
  - In workspaces, use `resolver = "3"` unless MSRV policy requires otherwise.
  - Do not add dependencies without explicit permission.
  - `lib.rs` and `mod.rs` files are for documentation, imports/exports, and const definitions. They should generally be free of behavior. It's acceptable to use them as a temporary location for code though.

# Documentation:

> Brevity is the soul of wit but details are poetry to devs.

## Plain text only:

No emojis or non-UTF-8 characters in documentation. 
A developer will read it, so a dev should be able to write it.

## It's ok not to document

Obvious implementation details don't need comments.
If a comment maps a known named behavior to code, just rename the code to match the behavior.

```rust
// Bad comment
struct E {
    /// Represents the state of `E`
    a: bool
}
```

```rust
// No comment is better
struct E {
    is_true: bool
}
```

## Do not use numbered or alphabetic chars to signify ordering

Lists and ordering are nice, but they make changes a pain.
Do not use numbered or alphabetically keyed lists/comments.

## README.MD
- Avoid huge generic markdown files, endless sections, emoji-heavy polish, mermaid charts, and aspirational architecture that the code does not support.
- No diagrams.
- Do not describe the status of the project. Documentation should state what is, or what will be. 
    - Status, if required, will be requested and separate from documentation.

## Design Docs
- They exist to discuss the reasoning and rational behind implementation details. 
  - It's not a "how-to" it's a "why we are doing it this way."
  - Implementation details such as code or variable names should be avoided in the main design doc.
  - This prevents us from getting locked in to implementation details which might not be valid.
- Describe the ideal state of the project as if it is complete. The status of the project or feature is irrelevant after a design has been drafted.
  - It's not a "todo" but a "this is the design."
  - This way it does need to be updated everytime something is implemented.
- May contain status updates or future planning *only* at the end of the document.
  - Code snippets are acceptable here.
- May contain outstanding questions or decisions to be made, but only at the end of the document.
  - - Split Outstanding questions into two categories: one for design decisions I must make and a category for questions that must be resolved through research.

## Library/Module Level
For Purpose, key concepts, usage patterns.

Start each module with the following format:

```rust
//! Crate Name - Module Name
//! ===========================
//!
//! Brief description of the module's purpose and functionality.
//! Include key concepts, main types, and usage patterns.
```

## Type and Inline
- No trivial comments that restate what the code does.
- Struct level: What the struct represents, its role, primary use cases
- Struct field level: Purpose of each field, constraints, relationships
- Function level: What it does, parameters, return values, error conditions


# Style

## Code shape:
  - Avoid generic scaffolding: many tiny files, empty files, constants-only modules, and common directory structures without project-specific reasoning.
  - Prefer small, idiomatic, boring code over over-engineered architecture.

## Function and variable names

Make function and variable names descriptive so we can avoid having to use documentation. Being understanable by it's name is preferable to documentation.

## Where clauses

Don't use where clauses for single items. `fn serialize<S: serde::Serializer>` fits on a single line, so just do that.

## Non-zero numeric invariants

When zero is invalid, prefer `NonZero*` types and use `NonZero*::new` as the
validation/control-flow boundary.

```rust
let Some(chunk_size) = NonZeroUsize::new(chunk_size) else {
    return Ok(None);
};
```

Prefer this over checking `value == 0` early and later calling `unwrap()`. The check and conversion should happen together, then the validated `NonZero*` value should be passed downstream. Use this for values like chunk sizes, divisors, batch sizes, and concurrency counts. Do not use it when zero is meaningful, such as “disabled”, “unlimited”, byte offset `0`, or an empty file.

Use NonZero*::MIN for initializing a value of 1.


## Non-empty list invariants

When an empty collection is invalid, encode the invariant with one required item plus
the remaining items, instead of carrying a plain list that must be remembered as
non-empty.

```rust
let mut files = files.into_iter();

let Some(one) = files.next() else {
    return Ok(None);
};

let files = Files {
    one,
    others: files.collect(),
};
```

## Keep validation visible at the call site

Avoid tiny helper functions whose main effect is to hide parsing, defaulting, invariant construction, or “this can’t fail” logic.

Prefer spelling out validation where the value enters the system, then pass the validated value downstream.

```rust
let Some(raw_chunk_size) = std::env::var("CHUNK_SIZE").ok() else {
    return Ok(default_chunk_size);
};

let chunk_size = raw_chunk_size
    .parse::<usize>()
    .map_err(|source| Error::InvalidEnv {
        key: "CHUNK_SIZE",
        value: raw_chunk_size,
        source,
    })?;

let Some(chunk_size) = NonZeroUsize::new(chunk_size) else {
    return Err(Error::InvalidEnvValue {
        key: "CHUNK_SIZE",
        message: "must be greater than zero",
    });
};
```

A helper is fine when it preserves the domain context in its name, parameters, and error type. Avoid generic helpers that erase that context or exist mostly to avoid writing a local `match`, `let Some(...) else`, or `map_err`.

## Prefer associated functions

If a type has behavior specific to it, than that should be an associated function rather than a free function.

Free functions should be rare.

## Errors

Error variants should not include "error" in their name. We already know they're errors.

Error types should be suffixed with "Err" to enhance readability by reducing the type's length.

```rust
enum ThisErr {
    Open,
    Read,
}
```


# Tests

- Public runtime behavior is tested from `crates/redbdber/tests`.
- Invalid macro input is tested through compile-fail UI fixtures.
- Internal unit tests are reserved for private algorithms that cannot be observed through a public contract.
- A contract is tested at one authoritative layer and is not duplicated at lower layers.
- Persistent storage identities, ordering identities, and physical names use exact golden assertions.
- redb-dependent semantics use real database integration tests.
- Debug assertions validate impossible internal states. They do not replace tests of caller-visible behavior.
- Test-only public APIs and test-only production features are not permitted.