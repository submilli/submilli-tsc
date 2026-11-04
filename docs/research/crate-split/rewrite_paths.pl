# ARC-007: old repository paths of crates/submilli-tsc to their new crates.
# perl -pi docs/research/crate-split/rewrite_paths.pl <files>
s#crates/submilli-tsc/libs#crates/submilli-tsc-core/libs#g;
s#crates/submilli-tsc/scripts/(copy-libs\.sh|gen-unicode)#crates/submilli-tsc-core/scripts/$1#g;
s#crates/submilli-tsc/scripts/gen-js-case-tables\.py#crates/submilli-tsc-syntax/scripts/gen-js-case-tables.py#g;
s#crates/submilli-tsc/src/(gostd|astdata|diagnostics|diag\.rs|jsnum\.rs|options\.rs)#crates/submilli-tsc-core/src/$1#g;
s#crates/submilli-tsc/src/(scanner_util|ast|printer|core)\b#crates/submilli-tsc-syntax/src/$1#g;
s#crates/submilli-tsc/src/frontend/(parser|scanner)#crates/submilli-tsc-syntax/src/frontend/$1#g;
s#crates/submilli-tsc/src/(binder)#crates/submilli-tsc-binder/src/$1#g;
s#crates/submilli-tsc/src/(checker|pseudochecker)#crates/submilli-tsc-checker/src/$1#g;
s#crates/submilli-tsc/src/frontend/(compiler|module)#crates/submilli-tsc-program/src/frontend/$1#g;
s#crates/submilli-tsc/tests/(soak\.rs|multi_program|program_drop\.rs|fixtures)#crates/submilli-tsc-conformance/tests/$1#g;
s#-p submilli-tsc --test soak#-p submilli-tsc-conformance --test soak#g;
