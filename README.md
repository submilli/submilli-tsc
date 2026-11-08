# Submilli's TypeScript compiler front end

This repository is a fork of [ts-rust](https://github.com/pingdotgg/ts-rust), a complete Rust port
of the native TypeScript 7 compiler (Go, `microsoft/TypeScript` under `tsc/`). We are turning it
into the compiler front end of Submilli: a type checker with no JavaScript emit, memory safe and
free of panics on untrusted input, written as idiomatic Rust, enforcing Submilli's stricter
language, and producing the runtime's `TypedAst`, `PackageDeclaration` and diagnostics that LLMs
can act on. The compiler runs in the host process; only the compiled program runs in Wasm.

The work is planned issue by issue in [docs/plan.md](docs/plan.md). Today the code is still the
fork point's port, with the upstream project's process and infrastructure removed: the language
service, emit, command line, Effect diagnostics and the other subsystems a checker does not need
are deleted by the plan's DEL issues.

## Two modes

- **`pin` mode** is exact TypeScript at the pin
  ([`microsoft/TypeScript@3e9236361fa9`](https://github.com/microsoft/TypeScript/commit/3e9236361fa97a9e6c685f4833ac457ae2d8c50a),
  7.1.0-beta; see [docs/upstream.md](docs/upstream.md)). It is the regression oracle: the ported
  compiler runner passes all 13,728 configurations of the pin's corpus, and no change may lose
  one except by deleting a listed feature.
- **`submilli` mode** is the product: fixed options, the runtime's prelude and package
  declarations as the only library, and the rules of [docs/divergences.md](docs/divergences.md).

## Documents

- [AGENTS.md](AGENTS.md): how work is done here (mission, priorities, modes, decision policy).
- [docs/plan.md](docs/plan.md): the issues, their order and acceptance.
- [docs/refactor-rules.md](docs/refactor-rules.md): what a change may alter.
- [docs/divergences.md](docs/divergences.md): every removal and language difference from
  TypeScript.
- [docs/runtime-contract.md](docs/runtime-contract.md) and
  [docs/contract-divergences.md](docs/contract-divergences.md): the runtime's compiler API,
  `PackageDeclaration` and `TypedAst`.
- [docs/decisions.md](docs/decisions.md), [docs/issues.md](docs/issues.md),
  [docs/clean-code.md](docs/clean-code.md), [docs/diagnostics.md](docs/diagnostics.md).
- [docs/architecture.md](docs/architecture.md): the pipeline, who owns what, and the port's
  conventions.

## Development

The toolchain is pinned in [rust-toolchain.toml](rust-toolchain.toml). The pinned TypeScript
checkout is read-only test data:

```sh
scripts/fetch-references.sh          # ~/git/refs/typescript and the submilli-public contract pin
scripts/check.sh                     # plan, selftest, refs, contract, fmt, codegen, clippy, tests, baselines, soak, ratchet, crashes, parity
scripts/check.sh --conformance       # plus the corpus floor in pin mode
```

The corpus floor (D-003) is the fork point's result for every configuration and baseline kind,
[conformance/baseline.tsv.gz](conformance/baseline.tsv.gz). `scripts/conformance.sh` runs the
corpus and `scripts/conformance-compare.py` fails on a lost pass or a new failure that
[conformance/exclusions.tsv](conformance/exclusions.tsv) does not list for a deleted feature.

The no-panic rule is enforced by a ratchet until the production lint gate (HRD-003): Clippy's
restriction and `disallowed_*` hits per production file in [lints/ratchet.tsv](lints/ratchet.tsv),
which may not rise, and an adversarial corpus through the CLI whose crashes
[lints/known-crashes.tsv](lints/known-crashes.tsv) lists, which may only shrink
([lints/README.md](lints/README.md)).

The compiler is a stack of crates (`docs/architecture.md`, "Crates"): `crates/submilli-tsc-core`,
`-syntax`, `-binder`, `-program` and `-checker`, the facade `crates/submilli-tsc` with the command
line, and the dev conformance harness `crates/submilli-tsc-conformance`.
`tools/ts_ast_codegen` generates `crates/submilli-tsc-core/src/astdata`, and
`tools/ts_diagnostics_codegen` generates the diagnostic catalog from the Go source.

## License

[MIT](LICENSE). The port keeps the licenses and notices of the code it ports: TypeScript
(Apache-2.0) and parts of the Go standard library (BSD-3-Clause). See [NOTICE.md](NOTICE.md).
