# Notices

ts-rust is licensed under the [MIT License](LICENSE).

ts-rust is a port of other projects. Those parts keep their original licenses and notices, so the
crates say `MIT AND Apache-2.0`.

## TypeScript

Copyright (c) Microsoft Corporation. Licensed under the Apache License, Version 2.0.

- The compiler source in `crates/` is a Rust port of the native TypeScript compiler (Go), from
  [microsoft/TypeScript](https://github.com/microsoft/TypeScript) and
  [microsoft/typescript-go](https://github.com/microsoft/typescript-go). We changed it: it is
  rewritten in Rust. [docs/upstream.md](docs/upstream.md) records the upstream revision.
- TypeScript's lib files are not in this repository: the dev harness reads them from the pinned
  TypeScript checkout as test data (`crates/submilli-tsc-core/src/frontend/bundled`).

- The AST schema (`tools/ts_ast_codegen/spec`) is copied from TypeScript, with edits for the Rust
  code generator ([PROVENANCE.md](tools/ts_ast_codegen/spec/PROVENANCE.md)).

License: [licenses/TypeScript-LICENSE.txt](licenses/TypeScript-LICENSE.txt). Third-party notices
of TypeScript: [licenses/TypeScript-NOTICE.txt](licenses/TypeScript-NOTICE.txt).

## Go

Copyright (c) 2009 The Go Authors. Licensed under the BSD 3-Clause License.

`crates/submilli-tsc-core/src/gostd` ports parts of the Go standard library that the compiler uses.

License: [licenses/Go-LICENSE.txt](licenses/Go-LICENSE.txt).

## Unicode data

Copyright (c) Unicode, Inc. Licensed under the Unicode License v3.

The tables in `crates/submilli-tsc-core/src/gostd/unicode_tables.rs` and
`crates/submilli-tsc-core/src/gostd/strconv_isprint.rs` come from Unicode data, through the Go packages
above.

License: [licenses/Unicode-LICENSE.txt](licenses/Unicode-LICENSE.txt).
