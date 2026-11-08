//! Upstream's `lower_local_types.rs`: how a lifted local type's key displays,
//! only (the pass itself runs on upstream's syntax tree, CD-001).

/// Separates a local type's source name from the rest of its key. No
/// identifier, package or mangled name contains it.
const MARKER: char = '%';

/// The source name of a type: a local type's key without its suffix.
pub(crate) fn display_type_name(name: &str) -> &str {
    name.split_once(MARKER).map_or(name, |(source, _)| source)
}

/// The type arguments, or parameters, of the type named `name` that the source
/// writes: all but those lifted from a local type's enclosing scope.
pub(crate) fn written_type_args<'a, T>(name: &str, args: &'a [T]) -> &'a [T] {
    args.get(lifted_type_params(name)..).unwrap_or_default()
}

fn lifted_type_params(name: &str) -> usize {
    name.split(MARKER)
        .nth(2)
        .and_then(|count| count.parse().ok())
        .unwrap_or(0)
}
