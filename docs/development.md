# Development

[Back to the README](../README.md)

```sh
cargo test --workspace                          # unit, conformance, fixture and planted tests
cargo clippy --workspace --all-targets -- -D warnings
cargo xtask mutants rust                        # each detection has a test that fails without it (about 40 s)
cargo kani --workspace -j --output-format=terse  # the proofs (about a minute); see "Proofs"
```

The TypeScript side. The package runs the core of the crate `archrules-core`, built as
WebAssembly into `packages/archrules/wasm`. `pnpm test` and the build make it with
`cargo xtask wasm`, which needs the target once: `rustup target add wasm32-unknown-unknown`.

```sh
pnpm install
cargo xtask wasm                                # the core for the package; run it after a change to the core before `vitest`
node xtask/node/bench-core.mjs                  # times the core from TypeScript on 3000 files and 120000 imports
pnpm test                                       # build, package tests with TypeScript 7.0.2, and the fixture under Vitest and node --test
pnpm typecheck
pnpm --filter archrules test:ts6                  # the package tests with TypeScript 6.0.3
pnpm --filter archrules test:ts71                 # the package tests with TypeScript 7.1.0-beta
cargo xtask mutants ts                          # the same proof for the TypeScript detections (about 25 s)
```

`cargo xtask mutants` with no argument runs both suites side by side. Each
mutation runs only the test that it names, and several copies of the sources run at the same
time (`MUTATION_JOBS`, default a third of the cores). Most Rust mutations are built once
for all, each behind a switch that the test binaries turn on at run time
([`xtask/src/mutants/schemata.rs`](../xtask/src/mutants/schemata.rs)), so the Rust suite
needs one build and not one for each mutation. The TypeScript mutations are switched the same way, and all of them
run in one Vitest run. A second argument keeps the mutations
whose name or file contains it, so after a change to one file you can check only that file:
`cargo xtask mutants ts imports.ts`. Run it when you change how code is read or
how a rule is evaluated; the ordinary tests are enough for other changes.

Nothing waits without end. A test of the package has 60 seconds
([`vitest.config.ts`](../packages/archrules/vitest.config.ts)), each program that a test or a
task starts has a limit after which it is stopped, and each CI job has 30 minutes. The test
files of the package share their imports in four workers, which is faster than one new
worker for each file.

The tests in `crates/archrules/tests/calls.rs` run rust-analyzer on the fixture
`fixtures/rust/calls`, and fail without it: `rustup component add rust-analyzer`.

The tasks of the repository are Rust, in the crate [`xtask`](../xtask), so working on archrules
needs only Rust and Node, and Kani for the [proofs](#proofs). The mutations are listed in
[`xtask/src/mutants/list.rs`](../xtask/src/mutants/list.rs). The `ts` suite also runs Node,
for Vitest and for the TypeScript parser, in the two helpers in [`xtask/node`](../xtask/node).

`pnpm --filter archrules test` runs the conformance cases, the planted fixture, the rule tests,
and the compiler on both fixtures. The conformance cases run three ways: against the core in
Rust, through its JSON in Rust, and from TypeScript through WebAssembly. A test that runs
Vitest by itself uses the module that is in `packages/archrules/wasm`, so build it again after a
change to the core; the loader fails with a clear message when the module is missing or
speaks another version of the JSON.

The fixtures are real crates that compile on stable. `crates/archrules/tests/fixtures_compile.rs`
runs `cargo check` on them. They depend only on the stub crates in `fixtures/rust/stubs`, so
they build without network access.

## Proofs

[Kani](https://model-checking.github.io/kani/) checks a property for every input up to a
size, where a test checks the inputs that it names. It also reports each panic, overflow and
index out of range that such an input can reach. Install it once. The setup downloads a solver
and a Rust toolchain of its own, which the other commands do not use:

```sh
cargo install --locked kani-verifier --version 0.69.0
cargo kani setup
```

Run it in the root of the repository, where it reads its settings from `Cargo.toml`. The
proofs are in a module `proofs` under `#[cfg(kani)]`, below the code that they check:

| Function | What is proved | For |
| --- | --- | --- |
| `glob_matches` in [`pattern.rs`](../crates/archrules-core/src/pattern.rs) | `*` takes any run of whole characters, as [SPEC section 2](../conformance/SPEC.md) says, although the match is on bytes | each glob and text of up to 5 bytes |
| `hex_value` in [`wire/json.rs`](../crates/archrules-core/src/wire/json.rs) | Four hex digits are read, and nothing else is | each 4 bytes |
| `Reader::unicode` in `wire/json.rs` | `\u` escapes give the characters that UTF-16 gives | each pair of escapes |
| `Reader::whole` in `wire/json.rs` | A number of plain digits that fits 32 bits is read exactly, and the loop over the digits never wraps | each 12 bytes that start with a digit |
| `varint` in [`rust/scip.rs`](../crates/archrules/src/rust/scip.rs) | A number of the index of rust-analyzer is read as it is written, and no other bytes cause a panic | each 64-bit number, and all bytes |
| `Fields::next` in `rust/scip.rs` | Each step takes some bytes or ends the message, so a broken index cannot hang the reader | each message of up to 32 bytes |
| `RequestBuffer` in [`archrules-wasm`](../crates/archrules-wasm/src/lib.rs) | The `unsafe` code reads what the caller wrote, stays inside the buffer, and frees it with the layout that reserved it | each length that WebAssembly allows |

Tests alone check the rest. That includes the short ways for the segments `a`, `*`, `a*` and
`*a`, which do not use `glob_matches`, and the numbers that `Reader::whole` gives to the
floating-point reader, such as `1e3`: the proof replaces that reader. Kani does not report
memory that is never freed, and it cannot run `archrules_call`, which uses thread-local values.

Run the proofs when you change one of these functions. Write a proof for a small function over
bytes or numbers, where the cases are too many to list, and then break the function to see the
proof fail. To keep a proof fast:

- Let its loops run to a constant, and not to a length that Kani chooses. That took the proof
  of `glob_matches` for 3 bytes from more than 55 seconds to 7.
- Replace `std::fmt::format`, or the method that calls it (`kani::stub`). Replace a function
  that has a proof of its own with what that proof lets it do.
- Take arrays of bytes. The proofs that built a `String` of any length did not end in 50
  seconds.

Do not use `--output-format=old` with `--harness-timeout`: Kani 0.69 then reports a proof that
ran out of time as verified.

## Continuous integration

[`.github/workflows/ci.yml`](../.github/workflows/ci.yml) runs on each push to `main` and
on each pull request:

- **Rust:** `cargo fmt --check`, clippy with warnings as errors, and `cargo test --workspace`.
- **Proofs:** `cargo kani` on the workspace.
- **TypeScript:** typecheck, `pnpm test` and the package tests with TypeScript 6 and 7.1, on Node
  22, 24 and 26. The job installs the WebAssembly target of Rust to build the core.
- **API references:** `pnpm api-docs`, with rustdoc warnings as errors.
- **Mutation check:** `cargo xtask mutants`, both suites.

## Releases

A release is a tag `vX.Y.Z`, the crates `archrules-core` and `archrules` on crates.io, and the
package `archrules` on npm.
[`.github/workflows/release.yml`](../.github/workflows/release.yml) makes it in one of two
ways:

- **Increment the version automatically.** Run the workflow on `main`:
  ```sh
  gh workflow run release.yml -f bump=patch    # or minor, major; or use the Actions tab
  ```
  It works on the latest `main` and first looks at the version `X.Y.Z` in the files there:
  - **No tag `vX.Y.Z` yet**, as for the first release: it releases `X.Y.Z` as it is and
    pushes the tag.
  - **The tag, but no npm package `X.Y.Z`**, because an earlier run failed after its push:
    it publishes that tag and does not make a new version.
  - **The tag and the npm package:** it increments the version, and pushes the commit
    "Release vX.Y.Z" and the tag to `main` together.

  Each run tests before it pushes or publishes. When a run fails, fix the cause and run it
  again: it continues where the other stopped, and never skips a version. It publishes the
  crates first and the npm package last, and it skips a crate that crates.io already has.
- **Set the version yourself.** Run `cargo xtask bump patch` (or `minor`,
  `major`, or an exact `X.Y.Z`), commit, and push the tag `vX.Y.Z`. The workflow checks that
  the tag matches the files, runs the tests, and publishes.

The version is in the workspace manifest and lockfile, both npm manifests, and the exact
Rust dependencies of the binding and compatibility crates.
`cargo xtask bump` changes all of them; `cargo xtask bump current` prints it and fails
when they disagree.

A version that is published cannot be changed or published again.

The root `Cargo.toml` keeps `publish = false` and the package keeps `"private": true`, so
`cargo publish` and `npm publish` from a checkout fail. Only the release job removes them,
in its own copy. `crates/archrules-wasm` and `xtask` have their own `publish = false` and are
never published.

A push made with the `GITHUB_TOKEN` of the run does not start other workflows, so CI does
not run on the release commit; the release job tests it instead.

### Transition from RefPact

The last RefPact release is `v0.9.0`. Start archrules at `v0.10.0` and keep the old tags.
When resuming a release, the workflow checks the package name and version on the tag.
The workflow publishes only the new names. The compatibility packages need a separate
release after the new packages have been verified.

Run [RefPact migration](../.github/workflows/transition.yml) on `main` in three stages.

1. Run `credentials` before the main release. It checks npm identity and crate ownership.
   These checks cannot guarantee permission to publish a new name.
2. After the main release, run `compatibility`. It installs the new packages in a clean
   project, then publishes the wrappers from `v0.10.0`. The Rust wrappers carry a
   deprecated maintenance badge and link to the [migration guide](migration.md).
3. Run `deprecate` after the wrappers are available. It checks the old and new imports
   together before marking the old npm package deprecated through 0.10.0. Leave the
   published versions available.

**Before the first release:**

1. Make the repository public. The pages of the packages on crates.io and npm link to the
   documents in it.
2. Add two secrets to the repository: `CARGO_REGISTRY_TOKEN`, a crates.io token that can
   publish new crates, and `NPM_TOKEN`, an npm token that can publish the unscoped
   package `archrules`.

**After the first release**, npm can trust the workflow, and the token is not needed. A
package has these settings only when it is published, so the first release needs the token.

1. On npm, in the settings of the package, add a trusted publisher: GitHub Actions, this
   repository, the workflow `release.yml`, no environment, with `npm publish` allowed.
2. Remove the secret `NPM_TOKEN`. While it is there, npm uses it when it cannot publish as
   a trusted publisher.

The workflow has two jobs. The first tests, publishes the crates and makes the file of the
npm package. The second publishes that file, and only it can ask for the token that npm
trusts: it checks out no code and installs nothing, so no code of a dependency runs with
that permission.

## Documentation

Three parts of the documentation are generated, and each is checked by a test or a build:

```sh
pnpm api-docs                                   # both API references
cargo doc --workspace --no-deps --open          # the Rust API reference only, in target/doc
pnpm --filter archrules-api-docs build            # the TypeScript API reference only, in packages/api-docs/out
```

- **API references.** They come from the doc comments. Each public item must have one: the
  crates have `#![warn(missing_docs)]`, which the clippy command above makes an error, and
  TypeDoc stops on an item without a comment. TypeDoc does not run on TypeScript 7, so
  `packages/api-docs` has its own TypeScript 6. It reads the same source.
- **The Rust examples of the README and of `docs/`.** `cargo test` compiles each one. The
  examples are copied to `crates/archrules/tests/readme_examples.md` with the lines that they
  need to compile, and a test fails when that file is not what the documents give. They are
  compiled and not run, because they name the modules of an example project.
- **[`conformance/CASES.md`](../conformance/CASES.md).** It shows each conformance case as text:
  the rule, and the report that the core prints for it. The conformance test fails when
  the file is not up to date.

To write the two generated files again:

```sh
ARCHRULES_UPDATE_README_EXAMPLES=1 cargo test -p archrules --test readme_examples
ARCHRULES_UPDATE_CASES=1 cargo test -p archrules --test conformance
```

The TypeScript examples of the documents are not compiled.

Two documents are for coding agents: [`skills/archrules/SKILL.md`](../skills/archrules/SKILL.md)
and [`context7.json`](../context7.json). They are written by hand, and the test
`readme_examples` fails when one names a function, a line of a report or a file that the code
and the guides do not have. The skill reads the guides in the installed crate and package.
For that, `docs/` of the crate and of the package has links to the guides. Cargo follows the
links, and the release job copies the guides into the npm package.

Run with Rust 1.99 stable, Kani 0.69.0, Node 26.11, pnpm 12.16, TypeScript 7.0.2, 6.0.3 and 7.1.0-beta, and Vitest 5.1.2, on Linux.
