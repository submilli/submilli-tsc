//! A program that a front end is asked about, owned: what its request
//! borrows, so that it is kept, written to a file, and asked about again.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use submilli_engine::{runtime_declarations, script_request};
use submilli_front_end::{
    FileId, ModulePath, PackageDeclaration, PackageModule, PackageRequest, PackageSurface,
    ScriptRequest, Sources,
};

/// What a compile call compiles, with what its caller gives it beside the
/// runtime's declarations and the standard library's.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Program {
    /// Its files, each a path and a text, in the order of their ids.
    files: Vec<(String, String)>,
    /// The packages it may import.
    dependencies: Vec<PackageDeclaration>,
    kind: Kind,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
enum Kind {
    /// The one file, a script.
    Script { mcps: Vec<PackageDeclaration> },
    Package {
        name: String,
        root: ModulePath,
        modules: Vec<(ModulePath, FileId)>,
        transitive: Vec<PackageDeclaration>,
        /// The overrides of the package's `config` module.
        config: Option<BTreeMap<String, String>>,
    },
}

impl Program {
    /// The script `source`, at `path`, of `request`.
    pub fn script(path: &str, source: &str, request: &ScriptRequest<'_>) -> Self {
        Self {
            files: vec![(path.to_string(), source.to_string())],
            dependencies: owned(request.dependencies),
            kind: Kind::Script {
                mcps: owned(request.mcp),
            },
        }
    }

    pub fn package(request: &PackageRequest<'_>) -> Self {
        Self {
            files: request
                .sources
                .iter()
                .map(|(_, file)| (file.path.as_str().to_string(), file.text().to_string()))
                .collect(),
            dependencies: owned(request.dependencies),
            kind: Kind::Package {
                name: request.name.to_string(),
                root: request.root_module.clone(),
                modules: request
                    .modules
                    .iter()
                    .map(|module| (module.path.clone(), module.file))
                    .collect(),
                transitive: owned(request.transitive),
                config: request.config.cloned(),
            },
        }
    }

    /// Its files, each with the id its call gave it.
    pub fn sources(&self) -> Sources {
        let mut sources = Sources::new();
        for (path, text) in &self.files {
            sources
                .add(path.as_str(), text)
                .expect("a source the call read");
        }
        sources
    }

    /// Asks about the program: a script's source and request, or a
    /// package's request.
    pub fn ask<T>(
        &self,
        script: impl FnOnce(&str, &ScriptRequest<'_>) -> T,
        package: impl FnOnce(&PackageRequest<'_>) -> T,
    ) -> T {
        let sources = self.sources();
        let stdlib = submilli_engine::runtime::stdlib_package_declarations();
        let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
        let dependencies: Vec<&PackageDeclaration> = self.dependencies.iter().collect();
        match &self.kind {
            Kind::Script { mcps } => {
                let (_, source) = sources.iter().next().expect("a script's source");
                let request = ScriptRequest {
                    dependencies: &dependencies,
                    mcp: &mcps.iter().collect::<Vec<_>>(),
                    ..script_request(&stdlib)
                };
                script(source.text(), &request)
            }
            Kind::Package {
                name,
                root,
                modules,
                transitive,
                config,
            } => {
                let runtime = runtime_declarations();
                let modules: Vec<PackageModule<'_>> = modules
                    .iter()
                    .map(|(path, file)| PackageModule { path, file: *file })
                    .collect();
                package(&PackageRequest {
                    name,
                    root_module: root,
                    modules: &modules,
                    sources: &sources,
                    prelude: runtime.prelude,
                    host: runtime.host,
                    stdlib: &stdlib,
                    dependencies: &dependencies,
                    transitive: &transitive.iter().collect::<Vec<_>>(),
                    config: config.as_ref(),
                    surface: PackageSurface::Public,
                })
            }
        }
    }
}

fn owned(declarations: &[&PackageDeclaration]) -> Vec<PackageDeclaration> {
    declarations.iter().copied().cloned().collect()
}
