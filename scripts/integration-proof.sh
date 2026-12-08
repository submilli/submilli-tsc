#!/usr/bin/env bash
# The runtime integration proof (INT-009, D-772): upstream's own test suites
# and conformance, run with this compiler as the engine's front end.
set -uo pipefail

usage() {
  cat <<'USAGE'
Usage: scripts/integration-proof.sh setup
       scripts/integration-proof.sh run <engine|tsc> <suite>...
       scripts/integration-proof.sh summary <engine|tsc> <suite>

`setup` exports upstream's tree at the contract pin (CONTRACT_PIN of
scripts/fetch-references.sh) from $SUBMILLI_PUBLIC_DIR (default
~/git/submilli-public, read only) into $INTEGRATION_PROOF_DIR/runtime
(default ~/scratch/int009/runtime), replacing any earlier export, and
changes it in two places: with the engine's feature `tsc-front-end`,
`EngineFrontEnd`'s two trait methods call this compiler's `TscFrontEnd`,
and the two conveniences that check without it (`typecheck_to_typed_ast`,
`typecheck_package_to_typed_ast`, which the TypeScript conformance and
tests that inspect the typed tree call) go through `EngineFrontEnd` and
the engine's Submilli rules, so every caller of upstream (its compile
entry points, its tests, the package builder, the server and the CLI)
compiles through this compiler.
`submilli-front-end` is unified (a `[patch]` of the git source with the
workspace's own crate), and this compiler's crates build optimized, as
this repository's gate tests them (release), while upstream's build as
its CI builds them.

`run` runs suites in a configuration, `engine` (upstream as it is) or
`tsc` (the feature on), each with its own target directory, writing
`<dir>/results/<config>/<suite>.log`:

  workspace   upstream's CI: SUBMILLI_SKIP_HTTP_TESTS=1 SUBMILLI_FULL_TEST=1
              cargo test --workspace --no-fail-fast
  typescript  its TypeScript conformance (crates/conformance, `typescript`)
  ecma262     its ECMA-262 conformance (crates/conformance, `conformance`)
  packages    its curated packages' tests: submilli build test --skip-network

and two diagnostic passes, which show what a first failure hides (the
report keeps their counts apart from the suites'):

  ecma262-behind  `ecma262` with the harness's `catch (e: Error)` written
                  `catch` (harness.ts, restored after the run)
  typescript-narrowed
                  `typescript` with the runner's types read past the slot
                  load a per-read `Narrowed` shares its span with
                  (typescript.rs, restored after the run)
  packages-each   `packages` one package at a time (`build test -p`), so
                  that a package that does not compile stops only itself

`summary` prints a suite's counts and failing tests from its log.
USAGE
}

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
dir=${INTEGRATION_PROOF_DIR:-$HOME/scratch/int009}
# Absolute, so the target directories and SUBMILLI_HOME, which the runs
# read from inside the export, stay beside it and not under it.
dir=$(mkdir -p "$dir" && cd "$dir" && pwd) || exit 1
tree=$dir/runtime
public=${SUBMILLI_PUBLIC_DIR:-$HOME/git/submilli-public}
pin=$(sed -n 's/^CONTRACT_PIN=\([0-9a-f]*\)$/\1/p' "$repo/scripts/fetch-references.sh")
[[ -n $pin ]] || { echo "no CONTRACT_PIN in scripts/fetch-references.sh" >&2; exit 2; }

setup() {
  rm -rf "$tree"
  mkdir -p "$tree"
  git -C "$public" archive "$pin" | tar -x -C "$tree" || exit 1

  # One crate `submilli-front-end`: this compiler's git dependency is the
  # workspace's own crate.
  cat >>"$tree/Cargo.toml" <<'TOML'

# INT-009: this compiler's dependency on the contract crate is this one.
[patch."https://github.com/submilli/submilli-runtime"]
submilli-front-end = { path = "crates/submilli-front-end" }

# INT-009: this compiler's crates as its gate tests them (release).
[profile.dev.package.submilli-tsc]
opt-level = 3
debug-assertions = false
overflow-checks = false
[profile.dev.package.submilli-tsc-core]
opt-level = 3
debug-assertions = false
overflow-checks = false
[profile.dev.package.submilli-tsc-syntax]
opt-level = 3
debug-assertions = false
overflow-checks = false
[profile.dev.package.submilli-tsc-binder]
opt-level = 3
debug-assertions = false
overflow-checks = false
[profile.dev.package.submilli-tsc-program]
opt-level = 3
debug-assertions = false
overflow-checks = false
[profile.dev.package.submilli-tsc-checker]
opt-level = 3
debug-assertions = false
overflow-checks = false
TOML

  local manifest=$tree/crates/interpreter/Cargo.toml
  perl -0pi -e "s|\\n\\[dependencies\\]\\n|\\n[features]\\n# INT-009: EngineFrontEnd compiles through this compiler.\\ntsc-front-end = [\"dep:submilli-tsc\"]\\n\\n[dependencies]\\nsubmilli-tsc = { path = \"$repo/crates/submilli-tsc\", optional = true }\\n|" "$manifest"
  grep -q '^tsc-front-end' "$manifest" || { echo "setup: no [dependencies] in $manifest" >&2; exit 1; }

  local front_end=$tree/crates/interpreter/src/front_end.rs
  perl -0pi -e 's|(impl FrontEnd for EngineFrontEnd \{\n)|#[cfg(feature = "tsc-front-end")]\nimpl FrontEnd for EngineFrontEnd {\n    fn parse_script(&self, source: String, file: FileId) -> Box<dyn ParsedScript> {\n        submilli_tsc::TscFrontEnd.parse_script(source, file)\n    }\n\n    fn check_package(&self, request: &PackageRequest<\x27_>) -> Result<CheckedPackage, CompileError> {\n        submilli_tsc::TscFrontEnd.check_package(request)\n    }\n}\n\n#[cfg(not(feature = "tsc-front-end"))]\n$1|' "$front_end"
  grep -q 'submilli_tsc::TscFrontEnd.check_package' "$front_end" || { echo "setup: no impl FrontEnd for EngineFrontEnd in $front_end" >&2; exit 1; }

  # The two conveniences that check without `EngineFrontEnd` (upstream's
  # TypeScript conformance and its tests that inspect the typed tree call
  # them): with the feature, each goes through `EngineFrontEnd` and then the
  # engine's Submilli rules, as upstream's compile pipeline does.
  local compile=$tree/crates/interpreter/src/compile.rs
  perl -0pi -e 's|\npub fn typecheck_to_typed_ast\(|\n#[cfg(not(feature = "tsc-front-end"))]\npub fn typecheck_to_typed_ast(|; s|\npub fn typecheck_package_to_typed_ast\(|\n#[cfg(not(feature = "tsc-front-end"))]\npub fn typecheck_package_to_typed_ast(|' "$compile"
  [[ $(grep -c '^#\[cfg(not(feature = "tsc-front-end"))\]$' "$compile") == 2 ]] || { echo "setup: no typecheck conveniences in $compile" >&2; exit 1; }
  cat >>"$compile" <<'RUST'

// INT-009: the conveniences through `EngineFrontEnd`, this compiler under the
// feature, followed by the engine's Submilli rules.
#[cfg(feature = "tsc-front-end")]
pub fn typecheck_to_typed_ast(source: &str, file: FileId) -> (TypedAst, Vec<Diagnostic>) {
    let stdlib = crate::runtime::stdlib_package_declarations();
    let stdlib_refs: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = script_request(&stdlib_refs);
    let result = crate::compiler_thread::run(|| {
        let CheckedScript {
            typed_ast,
            mut diagnostics,
        } = EngineFrontEnd
            .parse_script(source.to_owned(), file)
            .check(&request)?;
        diagnostics.extend(
            crate::typechecker::rules::check_script_submilli(
                &typed_ast,
                &script_rule_dependencies(&request),
            )
            .map_err(|error| error.with_prior_diagnostics(&diagnostics))?,
        );
        Ok((typed_ast, diagnostics))
    });
    match result {
        Ok(result) => result,
        Err(error) => (
            TypedAst::new(),
            error
                .with_limit_span_cut(|span_file| (span_file == file).then_some(source))
                .into_diagnostics(file),
        ),
    }
}

#[cfg(feature = "tsc-front-end")]
pub fn typecheck_package_to_typed_ast(
    package_name: &str,
    root_module: ModulePath,
    modules: &[PackageSourceModule<'_>],
) -> (TypedAst, Vec<Diagnostic>) {
    let sources = match package_sources(modules) {
        Ok(sources) => sources,
        Err(error) => return (TypedAst::new(), error.into_diagnostics(FileId(0))),
    };
    let package_modules = package_modules(&sources);
    let stdlib = crate::runtime::stdlib_package_declarations();
    let stdlib_refs: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let runtime = runtime_declarations();
    let request = PackageRequest {
        name: package_name,
        root_module: &root_module,
        modules: &package_modules,
        sources: &sources,
        prelude: runtime.prelude,
        host: runtime.host,
        stdlib: &stdlib_refs,
        dependencies: &[],
        transitive: &[],
        config: None,
        surface: PackageSurface::Public,
    };
    let result = crate::compiler_thread::run(|| {
        let CheckedPackage {
            typed_ast,
            declaration,
            mut diagnostics,
        } = EngineFrontEnd.check_package(&request)?;
        diagnostics.extend(
            crate::typechecker::rules::check_package_submilli(
                &typed_ast,
                &declaration,
                &crate::front_end::PackageDeclarations::of(&request).rule_dependencies(),
            )
            .map_err(|error| error.with_prior_diagnostics(&diagnostics))?,
        );
        Ok((typed_ast, diagnostics))
    });
    result.unwrap_or_else(|error| {
        (
            TypedAst::new(),
            cut_package_limit_span(error, &sources).into_diagnostics(FileId(0)),
        )
    })
}
RUST
  echo "setup: $tree at ${pin:0:8}, with feature tsc-front-end"
}

run_suite() {
  local config=$1 suite=$2 feature=
  # A workspace run names the engine's package; a run of one package names
  # its dependency as that package's manifest does (`interpreter`).
  if [[ $config == tsc ]]; then
    [[ $suite == workspace ]] && feature=submilli-engine/tsc-front-end || feature=interpreter/tsc-front-end
  fi
  # The engine configuration passes an empty feature list.
  local features=(--features "$feature")
  local out=$dir/results/$config
  mkdir -p "$out"
  export CARGO_TARGET_DIR=$dir/target-$config
  export SUBMILLI_SKIP_HTTP_TESTS=1 SUBMILLI_TELEMETRY=0
  # Every store and setting a run writes is the scratch directory's, never
  # the user's home.
  export SUBMILLI_HOME=$dir/home-$config
  (
    cd "$tree" || exit 1
    case $suite in
      workspace) SUBMILLI_FULL_TEST=1 SUBMILLI_TEST_NIGHTLY_ONLY=0 cargo test --workspace --no-fail-fast "${features[@]}" ;;
      typescript) SUBMILLI_TEST_NIGHTLY_ONLY=1 cargo test -p conformance --test typescript --no-fail-fast "${features[@]}" ;;
      ecma262) SUBMILLI_TEST_NIGHTLY_ONLY=1 cargo test -p conformance --test conformance --no-fail-fast "${features[@]}" ;;
      ecma262-behind)
        # The export's own harness is put back from upstream at the pin
        # however the run ends, so no later run measures the edited one.
        local harness=crates/conformance/harness.ts
        trap 'git -C "$public" show "$pin:$harness" >"$harness"' EXIT
        git -C "$public" show "$pin:$harness" >"$harness" || exit 1
        sed -i.bak 's/} catch (e: Error) {/} catch {/' "$harness" && rm -f "$harness.bak"
        grep -q '} catch {' "$harness" || { echo "ecma262-behind: no typed catch in $harness at the pin" >&2; exit 2; }
        SUBMILLI_TEST_NIGHTLY_ONLY=1 cargo test -p conformance --test conformance --no-fail-fast "${features[@]}"
        ;;
      typescript-narrowed)
        # The runner keeps the first reference at a span; in a per-read
        # `Narrowed` (D-305) that is the slot load, of the declared type.
        # The pass skips that load, as the runner skips a parameter's
        # input. The export's runner is put back from upstream at the pin
        # however the run ends.
        local runner=crates/conformance/tests/typescript.rs
        trap 'git -C "$public" show "$pin:$runner" >"$runner"' EXIT
        git -C "$public" show "$pin:$runner" >"$runner" || exit 1
        perl -0pi -e 's/(    let conversions = implicit_string_conversion_nodes\(typed\);\n)/$1    let narrowed_sources: std::collections::BTreeSet<ExprId> = (0..typed.exprs_len())\n        .filter_map(|i| {\n            let narrowed = typed.try_expr(ExprId(i as u32)).ok()?;\n            let TypedExprKind::Narrowed { source, .. } = &narrowed.kind else { return None };\n            (typed.try_expr(*source).ok()?.span == narrowed.span).then_some(*source)\n        })\n        .collect();\n/; s/parameter_inputs\.contains\(&id\) \|\| conversions\.contains\(&id\)/parameter_inputs.contains(&id) || conversions.contains(&id) || narrowed_sources.contains(&id)/' "$runner"
        [[ $(grep -c 'narrowed_sources' "$runner") == 2 ]] || { echo "typescript-narrowed: the runner at the pin no longer has the patched lines" >&2; exit 2; }
        SUBMILLI_TEST_NIGHTLY_ONLY=1 cargo test -p conformance --test typescript --no-fail-fast "${features[@]}"
        ;;
      packages)
        # As upstream's `packages.yml`: the two packages with required
        # build settings are installed first, into this run's own store.
        cargo run -p submilli "${features[@]}" -- build publish-local -p @submilli/salesforce --config orgUrl=https://example.my.salesforce.com \
          && cargo run -p submilli "${features[@]}" -- build publish-local -p @submilli/zendesk --config accountUrl=https://example.zendesk.com \
          && cargo run -p submilli "${features[@]}" -- build test --skip-network
        ;;
      packages-each)
        cargo run -p submilli "${features[@]}" -- build publish-local -p @submilli/salesforce --config orgUrl=https://example.my.salesforce.com \
          && cargo run -p submilli "${features[@]}" -- build publish-local -p @submilli/zendesk --config accountUrl=https://example.zendesk.com \
          || exit 1
        local package config_arg
        for package in $(sed -n 's|^path = "packages/\(.*\)"$|\1|p' submilli.toml); do
          config_arg=()
          case $package in
            salesforce) config_arg=(--config orgUrl=https://example.my.salesforce.com) ;;
            zendesk) config_arg=(--config accountUrl=https://example.zendesk.com) ;;
          esac
          echo "=== @submilli/$package"
          "$CARGO_TARGET_DIR/debug/submilli" build test -p "@submilli/$package" "${config_arg[@]+"${config_arg[@]}"}" --skip-network
          echo "=== @submilli/$package: exit $?"
        done
        ;;
      *) echo "unknown suite: $suite" >&2; exit 2 ;;
    esac
  ) >"$out/$suite.log" 2>&1
  echo "$config $suite: exit $? ($out/$suite.log)"
}

summary() {
  local log=$dir/results/$1/$2.log
  [[ -f $log ]] || { echo "no log $log" >&2; exit 1; }
  if [[ $2 == packages-each ]]; then
    grep -E '^=== @submilli/.*: exit|^[0-9]+ passed, [0-9]+ failed' "$log"
    return
  fi
  grep -E '^test result:|^     Running |^conformance: |^typescript: |conformance failure\(s\)' "$log"
  echo "--- failing:"
  grep -E '^test .* \.\.\. FAILED$' "$log" | sed -e 's/^test //' -e 's/ \.\.\. FAILED$//'
}

case ${1:-} in
  setup) setup ;;
  run)
    (($# >= 3)) || { usage >&2; exit 2; }
    config=$2; shift 2
    [[ $config == engine || $config == tsc ]] || { usage >&2; exit 2; }
    for suite in "$@"; do run_suite "$config" "$suite"; done
    ;;
  summary) (($# == 3)) || { usage >&2; exit 2; }; summary "$2" "$3" ;;
  -h | --help) usage ;;
  *) usage >&2; exit 2 ;;
esac
