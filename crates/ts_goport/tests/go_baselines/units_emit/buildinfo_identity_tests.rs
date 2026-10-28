//! Port of the no-mapper part of
//! internal/execute/incremental/buildinfo_contentmapper_test.go (tsgo#4712):
//! DEL-001 deleted the content mappers, so the current identities are Go's
//! of a host without a mapper project (nil). A build info that a mapper run
//! wrote still records its identities, and the old program is not reused.

use crate::support::vfstest::{self, MapFile};
use std::rc::Rc;
use ts_goport::core::version;
use ts_goport::execute::incremental::BuildInfo;
use ts_goport::execute::incremental::incremental::BuildInfoReader;
use ts_goport::execute::incremental::program::read_build_info_program;
use ts_goport::frontend::compiler::{CompilerHost, new_compiler_host};
use ts_goport::frontend::tsoptions::{ParsedCommandLine, ParsedOptions};
use ts_goport::prelude::*;

// Go: incremental/buildinfo_contentmapper_test.go:72 fakeBuildInfoReader
struct FakeBuildInfoReader {
    build_info: Option<BuildInfo>,
}

impl BuildInfoReader for FakeBuildInfoReader {
    fn read_build_info(&self, _config: &ParsedCommandLine) -> Option<BuildInfo> {
        self.build_info.clone()
    }
}

/// A config with no content mappers and a host with no mapper project.
fn config_and_host() -> (ParsedCommandLine, Rc<dyn CompilerHost>) {
    let config = ParsedCommandLine {
        parsed_config: ParsedOptions {
            compiler_options: Rc::new(CompilerOptions::default()),
            ..Default::default()
        },
        ..Default::default()
    };
    let host = new_compiler_host(
        "/",
        vfstest::from_map(Vec::<(String, MapFile)>::new(), true),
        "",
        None,
        None,
    );
    (config, host)
}

/// An otherwise valid, incremental build info with `identities`.
fn build_info(identities: Option<Vec<String>>) -> BuildInfo {
    BuildInfo {
        version: version().to_string(),
        file_names: Some(vec!["/src/a.ts".to_string()]),
        content_mapper_identities: identities,
        ..BuildInfo::default()
    }
}

// Go: incremental/buildinfo_contentmapper_test.go:129 TestReadBuildInfoProgramContentMapperIdentityMismatch
// PORT: the current project has no mappers (DEL-001), so any recorded
// identity is a mismatch.
#[test]
fn test_read_build_info_program_content_mapper_identity_mismatch() {
    let (config, host) = config_and_host();
    let program = read_build_info_program(
        &config,
        &FakeBuildInfoReader {
            build_info: Some(build_info(Some(vec!["vue@1.0.0".to_string()]))),
        },
        &*host,
    );
    assert!(
        program.is_none(),
        "expected the old program to be discarded when the build info records mapper identities"
    );
}

/// No identities, or an empty list (Go `slices.Equal` of nil and empty),
/// match a host without mappers: the old program is reused.
// PORT: not in Go (the counterpart of the mismatch test).
#[test]
fn test_read_build_info_program_without_content_mapper_identities() {
    for identities in [None, Some(Vec::new())] {
        let (config, host) = config_and_host();
        let program = read_build_info_program(
            &config,
            &FakeBuildInfoReader {
                build_info: Some(build_info(identities.clone())),
            },
            &*host,
        );
        assert!(
            program.is_some(),
            "{identities:?}: the old program is reused"
        );
    }
}
