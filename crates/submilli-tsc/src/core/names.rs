//! `Name`, a symbol name as a 4-byte id, and `Names`, the interner of one
//! `Ast` that gives those ids and keeps their text.
//!
//! A `Name` means nothing without its `Names`, as a `Node` means nothing without
//! its `Ast`: it has no text of its own, and it does not order, print or
//! compare with a `str`. Code asks `ast.names.text(&name)`. A name that the
//! compiler itself tests or looks up is a constant of the fixed seed list
//! (`well_known_names!`), which every `Names` starts from, so a test of it
//! compares ids and needs no owner.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::hash::{BuildHasherDefault, Hasher};

/// A symbol name and symbol table key (Go `string`). `Names` stores each
/// distinct text once, so equal texts have equal ids and `==` compares ids. The
/// low bit of the id is set when the text starts with
/// `INTERNAL_SYMBOL_NAME_PREFIX` (`Name::is_internal`). Id 0 is "".
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct Name(u32);

impl Name {
    /// True when the text is "", which only id 0 has.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0 == 0
    }

    /// True when the text starts with `INTERNAL_SYMBOL_NAME_PREFIX`.
    /// The id holds this bit, so this reads no text.
    #[inline]
    #[must_use]
    pub fn is_internal(&self) -> bool {
        self.0 & INTERNAL_BIT != 0
    }

    /// True when the text is `INTERNAL_SYMBOL_NAME_DEFAULT` ("default").
    #[inline]
    #[must_use]
    pub fn is_default_symbol_name(&self) -> bool {
        *self == Name::DEFAULT
    }

    /// The hash that a symbol table keeps a name by. Table order does not
    /// depend on it: an entry stays where it was inserted.
    // The sequence number, not the id: the id's low bit is the internal bit.
    // Two rounds, because a source chooses which names it interns: the low bits
    // of one product, which pick the index slot, depend only on the low bits of
    // the number, so names 1024 apart would all start at one slot.
    #[inline]
    pub(crate) fn table_hash(&self) -> u32 {
        const K: u32 = 0x9E37_79B9;
        let hash = (self.0 >> 1).wrapping_mul(K);
        let hash = (hash ^ (hash >> 15)).wrapping_mul(K);
        hash ^ (hash >> 16)
    }

    /// The 4-byte id, for a packed node column (`ast::store::NodeKids`).
    /// It means nothing without the `Names` that gave it.
    #[inline]
    #[must_use]
    pub(crate) fn id(&self) -> u32 {
        self.0
    }

    /// The name whose `Name::id` is `id`.
    #[inline]
    #[must_use]
    pub(crate) fn from_id(id: u32) -> Name {
        Name(id)
    }
}

/// Chunk `k` holds `FIRST_CHUNK << k` texts, so a few chunks cover all ids.
const FIRST_CHUNK_SHIFT: u32 = 10;
const FIRST_CHUNK: usize = 1 << FIRST_CHUNK_SHIFT;
/// With `FIRST_CHUNK`, this many chunks hold `SEQ_LIMIT` texts.
const CHUNKS: usize = 22;
/// Every sequence number is below this, so `seq << 1 | 1` fits in a `u32`.
const SEQ_LIMIT: u32 = 1 << 31;
/// The id bit that `Name::is_internal` reads.
const INTERNAL_BIT: u32 = 1;

/// The id of the text at sequence number `seq`. `internal` is
/// `Name::is_internal`.
const fn id_of(seq: u32, internal: bool) -> u32 {
    (seq << 1) | (internal as u32)
}

/// True when `text` starts with `INTERNAL_SYMBOL_NAME_PREFIX`, for the constants
/// of the seed list: `str::starts_with` is not `const`. It runs at compile time.
const fn is_internal_text(text: &str) -> bool {
    let prefix = crate::ast::INTERNAL_SYMBOL_NAME_PREFIX.as_bytes();
    let text = text.as_bytes();
    if text.len() < prefix.len() {
        return false;
    }
    let mut index = 0;
    while index < prefix.len() {
        if text[index] != prefix[index] {
            return false;
        }
        index += 1;
    }
    true
}

/// The sequence number of `text` in the seed list, for its constant. A text
/// that is not there has none, which stops the build.
const fn seed_seq(text: &str) -> u32 {
    let mut index = 0;
    while index < SEED.len() {
        if is_same_text(text, SEED[index]) {
            return index as u32 + 1;
        }
        index += 1;
    }
    panic!("a seed constant has no text in the list")
}

/// `==` of two `str`s, which a `const fn` cannot use.
const fn is_same_text(left: &str, right: &str) -> bool {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    if left.len() != right.len() {
        return false;
    }
    let mut index = 0;
    while index < left.len() {
        if left[index] != right[index] {
            return false;
        }
        index += 1;
    }
    true
}

/// The fixed seed list: each `Name` constant and its text, in the order of
/// their sequence numbers, which start at 1 because id 0 is "". A constant holds
/// its id, so it needs no `Names` and no lookup, and `Names::new` puts the texts
/// at these ids.
macro_rules! well_known_names {
    ($($(#[$meta:meta])* $name:ident = $text:expr;)*) => {
        impl Name {
            $(
                $(#[$meta])*
                pub const $name: Name =
                    Name(id_of(seed_seq($text), is_internal_text($text)));
            )*
        }

        /// The texts of the seed list, from sequence number 1 on.
        const SEED: &[&str] = &[$($text),*];
    };
}

well_known_names! {
    DEFAULT = crate::ast::INTERNAL_SYMBOL_NAME_DEFAULT;
    EXPORT_EQUALS = crate::ast::INTERNAL_SYMBOL_NAME_EXPORT_EQUALS;
    THIS = crate::ast::INTERNAL_SYMBOL_NAME_THIS;
    INTERNAL_CALL = crate::ast::INTERNAL_SYMBOL_NAME_CALL;
    INTERNAL_CONSTRUCTOR = crate::ast::INTERNAL_SYMBOL_NAME_CONSTRUCTOR;
    INTERNAL_NEW = crate::ast::INTERNAL_SYMBOL_NAME_NEW;
    INTERNAL_INDEX = crate::ast::INTERNAL_SYMBOL_NAME_INDEX;
    INTERNAL_EXPORT_STAR = crate::ast::INTERNAL_SYMBOL_NAME_EXPORT_STAR;
    INTERNAL_GLOBAL = crate::ast::INTERNAL_SYMBOL_NAME_GLOBAL;
    INTERNAL_MISSING = crate::ast::INTERNAL_SYMBOL_NAME_MISSING;
    INTERNAL_TYPE = crate::ast::INTERNAL_SYMBOL_NAME_TYPE;
    INTERNAL_OBJECT = crate::ast::INTERNAL_SYMBOL_NAME_OBJECT;
    INTERNAL_COMPUTED = crate::ast::INTERNAL_SYMBOL_NAME_COMPUTED;
    INTERNAL_ASSIGNMENT_DECLARATION = crate::ast::INTERNAL_SYMBOL_NAME_ASSIGNMENT_DECLARATION;
    INTERNAL_INSTANTIATION_EXPRESSION = crate::ast::INTERNAL_SYMBOL_NAME_INSTANTIATION_EXPRESSION;
    INTERNAL_IMPORT_ATTRIBUTES = crate::ast::INTERNAL_SYMBOL_NAME_IMPORT_ATTRIBUTES;
    EXPORTS = "exports";
    MODULE = "module";
    CONST = "const";
    EVAL = "eval";
    ARGUMENTS = "arguments";
    BIND = "bind";
    ZERO = "0";
    ARG = "arg";
    ARGS = "args";
    IMPORT_META_EXPRESSION = "ImportMetaExpression";
    T = "T";
    UNDEFINED = "undefined";
    UNKNOWN = "unknown";
    BUILTIN_ITERATOR_RETURN = "BuiltinIteratorReturn";
    DONE = "done";
    GLOBAL_THIS = "globalThis";
    LENGTH = "length";
    META = "meta";
    PROTOTYPE = "prototype";
    SET = "set";
    THEN = "then";
    VALUE = "value";
    WITH = "with";
    WRITABLE = "writable";
}

/// Hasher for `u64` keys that already are a `hash_text` hash, so a lookup does
/// not hash the text again.
#[derive(Default)]
struct HashIsKey(u64);

impl Hasher for HashIsKey {
    fn finish(&self) -> u64 {
        self.0
    }

    /// Only `write_u64` runs: every key is a `u64`.
    fn write(&mut self, bytes: &[u8]) {
        self.0 = bytes
            .iter()
            .fold(self.0, |hash, &byte| hash.rotate_left(8) ^ u64::from(byte));
    }

    fn write_u64(&mut self, hash: u64) {
        self.0 = hash;
    }
}

/// The ids of the texts of one `Names`, by the `hash_text` hash of the text.
#[derive(Default)]
struct TextIds {
    ids: HashMap<u64, u32, BuildHasherDefault<HashIsKey>>,
    /// Texts whose hash another text in `ids` already has. This map has a hash
    /// of its own, with a key: a source can choose texts of one Fx hash, which
    /// would all share a chain here. Nothing walks it, so the key reaches no
    /// output.
    collisions: HashMap<Box<str>, u32>,
}

/// The texts of ids of one chunk (`Names::chunks`).
type Chunk = Box<[OnceCell<Box<str>>]>;

/// The interner of one `Ast`: every distinct text once, by id. `intern` adds to
/// it through a shared reference, as a parse, a bind and a check all do, and a
/// text stays where it is until the `Names` drops, so `text` gives a borrow of
/// the `Names` with no guard.
pub struct Names {
    /// The text of sequence number `seq` (`id >> 1`), in chunks that double
    /// (`slot`), so growing moves no text. Sequence number 0 is "", which has no
    /// entry.
    chunks: [OnceCell<Chunk>; CHUNKS],
    /// The next sequence number.
    next: Cell<u32>,
    /// The ids by text. No method holds a borrow past its return, so its
    /// `try_borrow`s cannot fail.
    ids: RefCell<TextIds>,
}

impl Default for Names {
    fn default() -> Self {
        Self::new()
    }
}

impl Names {
    /// The interner of a new `Ast`, with the seed list at the ids of its
    /// constants.
    #[must_use]
    pub fn new() -> Self {
        let names = Names {
            chunks: [const { OnceCell::new() }; CHUNKS],
            next: Cell::new(1),
            ids: RefCell::default(),
        };
        for text in SEED {
            names.intern(text);
        }
        names
    }

    /// The name of `text`, made at its first use.
    pub fn intern(&self, text: &str) -> Name {
        if text.is_empty() {
            return Name::default();
        }
        self.intern_hashed(text, hash_text(text))
    }

    /// The name of `text` if some `intern` made it, and no new name. A lookup by
    /// a text it computes takes this: a table holds interned names only, so a miss
    /// here is a miss in every table, and the text is not kept. A program can
    /// ask for far more texts than it holds (nested classes times private names).
    #[must_use]
    pub fn find(&self, text: &str) -> Option<Name> {
        if text.is_empty() {
            return Some(Name::default());
        }
        self.find_hashed(text, hash_text(text))
    }

    /// The text of `name`, which lives as long as this `Names`.
    // The `expect` is the base's, for a name of another `Names` past the end of
    // this one (`docs/architecture.md`, "A new failure mode"): SAF-002 owns it.
    #[inline]
    #[must_use]
    pub fn text(&self, name: &Name) -> &str {
        let seq = name.0 >> 1;
        if seq == 0 {
            return "";
        }
        self.stored(seq).expect("unknown name id")
    }

    /// `text` of `intern` of `text`: a copy that lives as long as this `Names`.
    pub fn stored_text(&self, text: &str) -> &str {
        self.text(&self.intern(text))
    }

    /// The text at sequence number `seq`, which is not 0.
    #[inline]
    fn stored(&self, seq: u32) -> Option<&str> {
        let (chunk, index) = slot(seq);
        let texts = self.chunks.get(chunk)?.get()?;
        texts.get(index)?.get().map(|text| &**text)
    }

    /// `intern` of a text that is not empty, with its hash.
    fn intern_hashed(&self, text: &str, hash: u64) -> Name {
        match self.find_hashed(text, hash) {
            Some(name) => name,
            None => self.insert(text, hash),
        }
    }

    /// The name of `text`, whose hash is `hash`, if `insert` made it.
    // PERF: always inline, as it has two callers: a flow walk interns one text
    // for each element access it compares, and a call here cost +3.1% on 3,000
    // of them (`#[inline]` alone does not hold).
    #[inline(always)]
    fn find_hashed(&self, text: &str, hash: u64) -> Option<Name> {
        let ids = self.ids.try_borrow().ok()?;
        let name = Name(*ids.ids.get(&hash)?);
        if self.text(&name) == text {
            return Some(name);
        }
        ids.collisions.get(text).map(|&id| Name(id))
    }

    /// Adds `text`, whose hash is `hash` and which `find_hashed` did not find.
    fn insert(&self, text: &str, hash: u64) -> Name {
        let seq = self.next.get();
        // `next` stays at most `SEQ_LIMIT`, and the `expect` is the base's
        // limit: SAF-002 owns it, with "too many file ids".
        let next = seq
            .checked_add(1)
            .filter(|&next| next <= SEQ_LIMIT)
            .expect("name id overflow");
        self.next.set(next);
        let internal = text.starts_with(crate::ast::INTERNAL_SYMBOL_NAME_PREFIX);
        let name = Name(id_of(seq, internal));
        let (chunk, index) = slot(seq);
        let texts = self.chunks.get(chunk).map(|texts| {
            texts.get_or_init(|| (0..FIRST_CHUNK << chunk).map(|_| OnceCell::new()).collect())
        });
        // `slot` puts every sequence number below `SEQ_LIMIT` in a chunk, and
        // `seq` is new, so the cell is empty.
        if let Some(cell) = texts.and_then(|texts| texts.get(index)) {
            let _ = cell.set(Box::from(text));
        }
        if let Ok(mut ids) = self.ids.try_borrow_mut() {
            let TextIds { ids, collisions } = &mut *ids;
            match ids.entry(hash) {
                Entry::Occupied(_) => {
                    collisions.insert(Box::from(text), name.0);
                }
                Entry::Vacant(entry) => {
                    entry.insert(name.0);
                }
            }
        }
        name
    }
}

/// Fx hash of `text`.
#[inline]
fn hash_text(text: &str) -> u64 {
    let mut hasher = rustc_hash::FxHasher::default();
    hasher.write(text.as_bytes());
    hasher.finish()
}

/// Chunk and slot of sequence number `seq`.
#[inline]
fn slot(seq: u32) -> (usize, usize) {
    // `seq` is below `SEQ_LIMIT`, so `chunk` is below `CHUNKS`. `ilog2` of a
    // number that is not 0, a shift below 32 and a difference of at most `seq`
    // cannot fail.
    let chunk = (seq >> FIRST_CHUNK_SHIFT).wrapping_add(1).ilog2();
    let start = ((1u32 << chunk).wrapping_sub(1)) << FIRST_CHUNK_SHIFT;
    (chunk as usize, seq.wrapping_sub(start) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every constant of the seed list is the name of its text in a new
    /// `Names`, with the internal bit of the text.
    #[test]
    fn seed_constants_are_the_names_of_their_texts() {
        let names = Names::new();
        for (name, text) in [
            (Name::DEFAULT, "default"),
            (Name::EXPORT_EQUALS, "export="),
            (Name::THIS, "this"),
            (Name::WRITABLE, "writable"),
            (Name::INTERNAL_CALL, crate::ast::INTERNAL_SYMBOL_NAME_CALL),
            (
                Name::INTERNAL_IMPORT_ATTRIBUTES,
                crate::ast::INTERNAL_SYMBOL_NAME_IMPORT_ATTRIBUTES,
            ),
        ] {
            assert_eq!(names.intern(text), name, "{text:?}");
            assert_eq!(names.text(&name), text);
        }
        for (seq, text) in (1..).zip(SEED) {
            let name = names.intern(text);
            assert_eq!(name.id() >> 1, seq, "{text:?}");
            let internal = text.starts_with(crate::ast::INTERNAL_SYMBOL_NAME_PREFIX);
            assert_eq!(name.is_internal(), internal, "{text:?}");
        }
        assert!(Name::INTERNAL_MISSING.is_internal());
        assert!(!Name::DEFAULT.is_internal());
        assert!(Name::DEFAULT.is_default_symbol_name());
        assert!(!Name::THIS.is_default_symbol_name());
    }

    /// "" is the name 0, an `intern` of a text gives one name, and a new text
    /// starts past the seed list.
    #[test]
    fn a_text_has_one_name() {
        let names = Names::new();
        assert_eq!(names.intern(""), Name::default());
        assert_eq!(names.text(&Name::default()), "");
        assert!(names.intern("").is_empty());
        assert!(!names.intern("x").is_empty());
        assert!(!Name::DEFAULT.is_empty());
        let name = names.intern("someName");
        assert_eq!(names.intern(&String::from("someName")), name);
        assert_ne!(names.intern("otherName"), name);
        assert_eq!(names.text(&name), "someName");
        assert!(name.id() >> 1 > SEED.len() as u32);
        assert!(!name.is_internal());
        let internal = format!("{}#private", crate::ast::INTERNAL_SYMBOL_NAME_PREFIX);
        assert!(names.intern(&internal).is_internal());
    }

    /// A text keeps its place while later names fill and open chunks, so a
    /// borrow from `text` stays good.
    #[test]
    fn a_text_stays_where_it_is_across_chunks() {
        let names = Names::new();
        let first = names.intern("first");
        let held = names.text(&first);
        let count = FIRST_CHUNK * 7;
        let all: Vec<Name> = (0..count)
            .map(|i| names.intern(&format!("name{i}")))
            .collect();
        assert!(std::ptr::eq(held, names.text(&first)));
        for (i, name) in all.iter().enumerate() {
            assert_eq!(names.text(name), format!("name{i}"));
            assert_eq!(names.intern(&format!("name{i}")), *name);
        }
    }

    /// `slot` gives every sequence number a place of its own, and the last
    /// one has a chunk.
    #[test]
    fn slots_are_dense() {
        let mut next = (0, 0);
        for seq in 0..(FIRST_CHUNK as u32 * 16) {
            let (chunk, index) = slot(seq);
            if index == 0 && seq != 0 {
                assert_eq!(next, (chunk, 0), "chunk {chunk} starts at {seq}");
            } else {
                assert_eq!((chunk, index), next, "seq {seq}");
            }
            next = if index + 1 == FIRST_CHUNK << chunk {
                (chunk + 1, 0)
            } else {
                (chunk, index + 1)
            };
        }
        let (chunk, index) = slot(SEQ_LIMIT - 1);
        assert!(chunk < CHUNKS);
        assert!(index < FIRST_CHUNK << chunk);
    }

    /// Two texts with one hash are two names: the second goes to `collisions`.
    #[test]
    fn texts_of_one_hash_keep_their_names() {
        let names = Names::new();
        let first = names.intern_hashed("first", 7);
        let second = names.intern_hashed("second", 7);
        let third = names.intern_hashed("third", 7);
        assert_ne!(first, second);
        assert_ne!(second, third);
        assert_eq!(names.intern_hashed("first", 7), first);
        assert_eq!(names.intern_hashed("second", 7), second);
        assert_eq!(names.intern_hashed("third", 7), third);
        assert_eq!(names.text(&second), "second");
    }

    /// A name stops at its `Names`: the same text can have another id in
    /// another one, and an id past the end is no text.
    #[test]
    fn each_names_gives_ids_of_its_own() {
        let (one, other) = (Names::new(), Names::new());
        let in_one = one.intern("a");
        let _ = other.intern("b");
        let in_other = other.intern("a");
        assert_ne!(in_one, in_other);
        assert_eq!(one.text(&in_one), other.text(&in_other));
        assert_eq!(one.stored(in_other.id() >> 1), None);
    }

    /// The sequence numbers stop where `seq << 1 | 1` still fits an id.
    #[test]
    #[should_panic(expected = "name id overflow")]
    fn the_last_sequence_number_is_the_limit() {
        let names = Names::new();
        names.next.set(SEQ_LIMIT);
        let _ = names.intern("oneTooMany");
    }

    /// `find` gives what `intern` made and makes nothing.
    #[test]
    fn find_adds_no_name() {
        let names = Names::new();
        let next = names.next.get();
        assert_eq!(names.find("neverInterned"), None);
        assert_eq!(names.next.get(), next);
        assert_eq!(names.find(""), Some(Name::default()));
        assert_eq!(names.find("default"), Some(Name::DEFAULT));
        let name = names.intern("interned");
        assert_eq!(names.find("interned"), Some(name));
    }

    /// `stored_text` keeps one copy of a text.
    #[test]
    fn a_stored_text_is_kept_once() {
        let names = Names::new();
        let held = names.stored_text("12345");
        assert!(std::ptr::eq(
            held,
            names.stored_text(&String::from("12345"))
        ));
        assert_eq!(names.stored_text(""), "");
    }

    /// The table hash fills the index: dense names of either kind use more
    /// than half of the slots of a table of twice their number.
    #[test]
    fn table_hashes_spread_over_the_index() {
        let names = Names::new();
        for prefix in ["", crate::ast::INTERNAL_SYMBOL_NAME_PREFIX] {
            let slots: rustc_hash::FxHashSet<u32> = (0..512)
                .map(|i| names.intern(&format!("{prefix}x{i}")).table_hash() & 1023)
                .collect();
            assert!(slots.len() > 256, "{prefix:?}: {}", slots.len());
        }
    }

    /// A source chooses which names a table holds, and fillers between them
    /// choose how far apart their ids are: names a stride apart spread too,
    /// over the slots and over the bits of `Table::filter`.
    #[test]
    fn table_hashes_spread_at_every_stride() {
        let strides = (0..20)
            .map(|shift| 1u32 << shift)
            .chain([3, 377, 987, 4181, 46368, 0x101, 0x10001]);
        for stride in strides {
            let hashes: Vec<u32> = (0..512)
                .map(|i| Name::from_id((41 + i * stride) << 1).table_hash())
                .collect();
            let slots: rustc_hash::FxHashSet<u32> = hashes.iter().map(|hash| hash & 1023).collect();
            assert!(slots.len() > 256, "stride {stride}: {}", slots.len());
            let filter: rustc_hash::FxHashSet<u32> = hashes.iter().map(|hash| hash >> 26).collect();
            assert!(filter.len() > 48, "stride {stride}: {}", filter.len());
        }
    }

    /// `Symbol::is_external_module` reads the text of the name: a module with
    /// a quoted name.
    #[test]
    fn an_external_module_has_a_quoted_name() {
        let ast = crate::ast::Ast::new();
        let module = |text: &str| crate::core::Symbol {
            flags: crate::flags::SymbolFlags::VALUE_MODULE,
            name: ast.names.intern(text),
            ..crate::core::Symbol::default()
        };
        assert!(module("\"pkg\"").is_external_module(&ast));
        assert!(!module("pkg").is_external_module(&ast));
    }

    /// A program made by the loader, with `source` as its one file.
    fn program_of(tag: &str, source: &str) -> crate::frontend::compiler::Program {
        let dir =
            std::env::temp_dir().join(format!("submilli_tsc_names_{}_{tag}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.ts"), source).unwrap();
        std::fs::write(
            dir.join("tsconfig.json"),
            r#"{ "compilerOptions": { "noLib": true, "types": [] }, "files": ["a.ts"] }"#,
        )
        .unwrap();
        let config = dir.join("tsconfig.json");
        let program = crate::program::load_input(crate::frontend::compiler::test_config::input_of(
            &config.to_string_lossy(),
        ))
        .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
        let _ = std::fs::remove_dir_all(&dir);
        program
    }

    /// The name of the first declaration of the one file of `program`.
    fn first_declared_name(program: &crate::frontend::compiler::Program) -> Name {
        let ast = program.ast();
        let file = crate::program::source_files(program)
            .into_iter()
            .find(|&file| {
                crate::ast::source_file_info(ast, file)
                    .file_name
                    .ends_with("/a.ts")
            })
            .expect("a.ts is in the program");
        let statement = file
            .statements(ast)
            .into_iter()
            .next()
            .expect("a statement");
        let declaration = statement
            .declaration_list(ast)
            .declarations(ast)
            .nodes(ast)
            .into_iter()
            .next()
            .expect("a declaration");
        declaration.name(ast).text_name(ast)
    }

    /// A private name is looked up in each enclosing class with a text of that
    /// class, which the lookup does not keep: D classes and P names ask for D * P
    /// texts, and a program holds only what it declares.
    #[test]
    fn a_lookup_keeps_no_computed_text() {
        const DEPTH: usize = 40;
        let mut source = String::from("class A {\n");
        for i in 0..DEPTH {
            source.push_str(&format!("#p{i} = 0;\n"));
        }
        source.push_str("m(x: A) {\n");
        source.push_str(&"class B { m() {\n".repeat(DEPTH));
        for i in 0..DEPTH {
            source.push_str(&format!("x.#p{i};\n"));
        }
        source.push_str(&"} }\n".repeat(DEPTH));
        source.push_str("} }\n");
        let program = program_of("private", &source);
        let names = &program.ast().names;
        let before = names.next.get();
        let mut pool = crate::program::CheckerPool::new(&program);
        for file in crate::program::source_files(&program) {
            let _ = crate::program::get_semantic_diagnostics(&mut pool, file);
        }
        drop(pool);
        let added = names.next.get() - before;
        assert!(
            (added as usize) < DEPTH * DEPTH / 4,
            "{added} names added for {DEPTH} classes and names"
        );
    }

    /// Two programs in a process each keep their names: ids restart in each, so
    /// one id has a text in each program, a read through its own `Ast` keeps
    /// its text while the other loads and after it drops, and a load does not
    /// depend on what ran before.
    #[test]
    fn two_programs_have_names_of_their_own() {
        let first = program_of("first", "const onlyInFirst = 1;\n");
        let name = first_declared_name(&first);
        let second = program_of("second", "const onlyInSecond = 2;\n");
        let other = first_declared_name(&second);
        assert_eq!(name.id(), other.id(), "ids restart in each program");
        assert_eq!(first.ast().names.text(&name), "onlyInFirst");
        assert_eq!(second.ast().names.text(&other), "onlyInSecond");
        drop(second);
        assert_eq!(first.ast().names.text(&name), "onlyInFirst");
        assert_eq!(first.ast().names.intern("onlyInFirst"), name);
    }
}
