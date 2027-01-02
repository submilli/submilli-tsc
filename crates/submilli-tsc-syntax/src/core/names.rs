//! `Name`, a symbol name as a 4-byte id, and `Names`, the interner of one
//! `Ast` that gives those ids and keeps their text.
//!
//! A `Name` means nothing without its `Names`, as a `Node` means nothing without
//! its `Ast`: it has no text of its own, and it does not order, print or
//! compare with a `str`. Code asks `ast.names.text(&name)`. A name that the
//! compiler itself tests or looks up is a constant of the fixed seed list
//! (`well_known_names!`), which every `Names` starts from, so a test of it
//! compares ids and needs no owner.
//!
//! A source chooses the texts it interns, and so which of them collide in a
//! hash and how far apart their ids are. So both hashes are keyed with the
//! program's keys (D-069): the text hash that finds an id is SipHash-1-3
//! under the program's `KeyedState`, and the table hash of a name
//! (`Name::table_hash`) a strongly universal hash of its sequence number
//! under a `TableKey` derived from it. Neither reaches output: no map here
//! is walked, and a symbol table keeps its entries in insertion order.
//!
//! The interner charges the program's `Budget` for each new name
//! (`Bound::NameCount`), and a name it does not know latches an internal
//! error there: both end the program at its boundary, which publishes
//! nothing that the empty text they answer reached.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::hash::{BuildHasher, BuildHasherDefault, Hasher};
use std::rc::Rc;

use submilli_tsc_core::budget::{Bound, Budget, Counter};
use submilli_tsc_core::failure::InternalError;
use submilli_tsc_core::hashing::{KeyedHashMap, KeyedState};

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

    /// The hash that a symbol table keeps a name by, under the program's
    /// `key`. Table order does not depend on it: an entry stays where it was
    /// inserted.
    // The sequence number, not the id: the id's low bit is the internal bit.
    // A source chooses which names it interns, and fillers between them how
    // far apart their numbers are, so the hash is keyed: Dietzfelbinger's
    // multiply-add-shift, `(a * seq + b) mod 2^64` shifted right by 32 with
    // `a` and `b` random 64-bit keys, is strongly universal on the 32 bits it
    // gives for any number below 2^33 (a sequence number is below 2^31): the
    // values of two names are a uniform pair over a draw of the keys. So are
    // any functions of each, and two names collide in the slot bits of the
    // index or the top bits of `Table::filter` with the probability of a fair
    // draw, whichever numbers a source picks. For one draw, an arithmetic
    // progression of numbers maps to a lattice, whose low bits can repeat
    // (a stride of 3 filled 166 of 1,024 slots with 512 names), so a
    // bijection of 32 bits, the two rounds of the base's table hash, mixes
    // the value; it keeps the pairs uniform.
    #[inline]
    pub(crate) fn table_hash(&self, key: TableKey) -> u32 {
        const K: u32 = 0x9E37_79B9;
        let product = u64::from(self.0 >> 1)
            .wrapping_mul(key.multiplier)
            .wrapping_add(key.addend);
        // The shift leaves 32 bits, so the conversion cannot fail.
        let hash = u32::try_from(product >> 32).unwrap_or_default();
        let hash = (hash ^ (hash >> 16)).wrapping_mul(K);
        let hash = (hash ^ (hash >> 15)).wrapping_mul(K);
        hash ^ (hash >> 16)
    }

    /// The 4-byte id, for a packed node column (`ast::store::NodeKids`).
    /// It means nothing without the `Names` that gave it.
    #[inline]
    #[must_use]
    pub fn id(&self) -> u32 {
        self.0
    }

    /// The name whose `Name::id` is `id`.
    #[inline]
    #[must_use]
    pub fn from_id(id: u32) -> Name {
        Name(id)
    }
}

/// The key of the symbol table hash of one program (`Name::table_hash`),
/// derived from the program's `KeyedState`, so every symbol arena of the
/// program, which take it from its `Names`, indexes a table alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableKey {
    multiplier: u64,
    addend: u64,
}

impl TableKey {
    /// The key that `keys` gives.
    #[must_use]
    pub fn new(keys: &KeyedState) -> Self {
        TableKey {
            multiplier: keys.derive(0),
            addend: keys.derive(1),
        }
    }

    /// The key of `KeyedState::for_tests`, for a test's symbol arena that has
    /// no `Names` at hand.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn for_tests() -> Self {
        Self::new(&KeyedState::for_tests())
    }
}

/// Chunk `k` holds `FIRST_CHUNK << k` texts, so a few chunks cover all ids.
const FIRST_CHUNK_SHIFT: u32 = 10;
const FIRST_CHUNK: usize = 1 << FIRST_CHUNK_SHIFT;
/// With `FIRST_CHUNK`, this many chunks hold `SEQ_LIMIT` texts.
const CHUNKS: usize = 22;
/// The bytes of a text that what reads it counts with its own: a longer one is
/// charged to the program's memory as it is made (HRD-002, D-2112), which a
/// program can make of short ones without an end.
const SHORT_TEXT: usize = 64;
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

/// The ids of the texts of one `Names`, by the `Names::hash_text` hash of the
/// text.
struct TextIds {
    ids: HashMap<u64, u32, BuildHasherDefault<HashIsKey>>,
    /// Texts whose hash another text in `ids` already has, by text, under the
    /// same keys. Nothing walks it, so the keys reach no output.
    collisions: KeyedHashMap<Box<str>, u32>,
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
    /// The program's hash keys: the text hash, and the table key from them.
    keys: KeyedState,
    table_key: TableKey,
    /// The program's budget, which the `Ast` shares.
    budget: Rc<Budget>,
}

impl Names {
    /// The interner of a new `Ast`, with the seed list at the ids of its
    /// constants, hashing under `keys` and charging `budget`.
    #[must_use]
    pub fn new(keys: KeyedState, budget: Rc<Budget>) -> Self {
        let names = Names {
            chunks: [const { OnceCell::new() }; CHUNKS],
            next: Cell::new(1),
            ids: RefCell::new(TextIds {
                ids: HashMap::default(),
                collisions: KeyedHashMap::with_hasher(keys.clone()),
            }),
            table_key: TableKey::new(&keys),
            keys,
            budget,
        };
        for text in SEED {
            names.intern(text);
        }
        names
    }

    /// An interner with the fixed keys of `KeyedState::for_tests` and a budget
    /// of the product's limits, for a test that needs no program.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn for_tests() -> Self {
        Self::new(KeyedState::for_tests(), Rc::default())
    }

    /// The program's hash keys, for the other maps whose keys a source
    /// chooses (`submilli_tsc_core::hashing`).
    #[must_use]
    pub fn keys(&self) -> &KeyedState {
        &self.keys
    }

    /// The key of the program's symbol tables.
    #[must_use]
    pub fn table_key(&self) -> TableKey {
        self.table_key
    }

    /// The program's budget.
    #[must_use]
    pub fn budget(&self) -> &Budget {
        &self.budget
    }

    /// The program's budget, shared: for the parts of a load that do not
    /// hold the `Ast` (the module resolver).
    #[must_use]
    pub fn shared_budget(&self) -> Rc<Budget> {
        Rc::clone(&self.budget)
    }

    /// The next sequence number: one more than the texts this table holds,
    /// for tests of what a read keeps.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn next_sequence(&self) -> u32 {
        self.next.get()
    }

    /// The name of `text`, made at its first use.
    pub fn intern(&self, text: &str) -> Name {
        if text.is_empty() {
            return Name::default();
        }
        self.intern_hashed(text, self.hash_text(text))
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
        self.find_hashed(text, self.hash_text(text))
    }

    /// The text of `name`, which lives as long as this `Names`. A name that
    /// this `Names` did not give, from another `Ast` past the end of this one
    /// (`docs/architecture.md`, "A new failure mode"), is a broken invariant:
    /// it latches an internal error in the program's budget and reads as "".
    #[inline]
    #[must_use]
    pub fn text(&self, name: &Name) -> &str {
        let seq = name.0 >> 1;
        if seq == 0 {
            return "";
        }
        match self.stored(seq) {
            Some(text) => text,
            None => self.unknown_name(*name),
        }
    }

    /// `text` of a name that has no text here. Out of line, so the read
    /// stays one compare.
    #[cold]
    #[inline(never)]
    fn unknown_name(&self, name: Name) -> &'static str {
        let _ = self.budget.fail(InternalError::new(format!(
            "Names::text: unknown name id {}: no name of this program has it",
            name.0
        )));
        ""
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
    /// Past the program's limit of names (`Bound::NameCount`) the limit
    /// latches, and the program fails at its boundary; the name is still
    /// given while the id space lasts, so the work that goes on until the
    /// boundary reads consistent texts. Past the id space, which the
    /// product's limit is, `text` reads as "" and nothing is added: an id
    /// would lose its top bit.
    fn insert(&self, text: &str, hash: u64) -> Name {
        let seq = self.next.get();
        let _ = self.budget.check(Bound::NameCount, u64::from(seq));
        let Some(next) = seq.checked_add(1).filter(|&next| next <= SEQ_LIMIT) else {
            return Name::default();
        };
        self.next.set(next);
        if text.len() > SHORT_TEXT {
            let bytes = u64::try_from(text.len()).unwrap_or(u64::MAX);
            let _ = self.budget.charge(Counter::ProgramMemory, bytes);
        }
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

impl Names {
    /// The keyed hash of `text` (SipHash-1-3 under the program's keys).
    #[inline]
    fn hash_text(&self, text: &str) -> u64 {
        self.keys.hash_one(text)
    }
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
        let names = Names::for_tests();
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
        let names = Names::for_tests();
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
        let names = Names::for_tests();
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
        let names = Names::for_tests();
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
        let (one, other) = (Names::for_tests(), Names::for_tests());
        let in_one = one.intern("a");
        let _ = other.intern("b");
        let in_other = other.intern("a");
        assert_ne!(in_one, in_other);
        assert_eq!(one.text(&in_one), other.text(&in_other));
        assert_eq!(one.stored(in_other.id() >> 1), None);
    }

    /// The sequence numbers stop where `seq << 1 | 1` still fits an id: the
    /// product's limit of names is the last sequence number, and a text past it
    /// latches the limit, reads as "" and adds nothing. (A name at the last
    /// number would make its chunk of 2^31 texts, so the test starts past it;
    /// `a_lower_limit_stops_the_names_there` gives the last name.)
    #[test]
    fn the_last_sequence_number_is_the_limit() {
        assert_eq!(
            submilli_tsc_core::budget::limits::MAX_NAMES,
            u64::from(SEQ_LIMIT - 1)
        );
        let names = Names::for_tests();
        let last = names.intern("theLast");
        names.next.set(SEQ_LIMIT);
        assert_eq!(names.budget().failure(), None);
        assert_eq!(names.intern("oneTooMany"), Name::default());
        assert_eq!(names.next.get(), SEQ_LIMIT);
        assert_eq!(names.find("oneTooMany"), None);
        let failure = names.budget().failure().cloned();
        let limit = submilli_tsc_core::failure::LimitExceeded::new(
            submilli_tsc_core::failure::LimitReason::Bound {
                bound: Bound::NameCount,
                max: submilli_tsc_core::budget::limits::MAX_NAMES,
            },
        );
        assert_eq!(failure, Some(limit.into()));
        // A text interned before still has its name.
        assert_eq!(names.intern("theLast"), last);
    }

    /// A program's limit of names below the id space latches at the first
    /// name past it, and the names go on, so the texts stay consistent.
    #[test]
    fn a_lower_limit_latches_and_the_names_go_on() {
        use submilli_tsc_core::budget::Limits;
        let max = u64::try_from(SEED.len()).unwrap() + 2;
        let budget = Rc::new(Budget::with_limits(
            Limits::PRODUCT.with_bound(Bound::NameCount, max),
        ));
        let names = Names::new(KeyedState::for_tests(), budget);
        let one = names.intern("one");
        let two = names.intern("two");
        assert_eq!(u64::from(two.id() >> 1), max, "the last name at the limit");
        assert_eq!(names.budget().failure(), None);
        let three = names.intern("three");
        let limit = submilli_tsc_core::failure::LimitExceeded::new(
            submilli_tsc_core::failure::LimitReason::Bound {
                bound: Bound::NameCount,
                max,
            },
        );
        assert_eq!(names.budget().failure(), Some(&limit.into()));
        assert_eq!(names.text(&three), "three");
        assert_ne!(names.intern("four"), three);
        assert_eq!((names.text(&one), names.text(&two)), ("one", "two"));
    }

    /// A name past the end of this `Names` reads as "" and latches an internal
    /// error, where the base panicked.
    #[test]
    fn an_unknown_name_latches_an_internal_error() {
        let (one, other) = (Names::for_tests(), Names::for_tests());
        for i in 0..10 {
            let _ = other.intern(&format!("n{i}"));
        }
        let foreign = other.intern("past");
        assert_eq!(one.budget().failure(), None);
        assert_eq!(one.text(&foreign), "");
        let Some(submilli_tsc_core::failure::Fatal::Internal(error)) = one.budget().failure()
        else {
            panic!("no internal error: {:?}", one.budget().failure());
        };
        assert!(
            error
                .message()
                .contains(&format!("unknown name id {}", foreign.id()))
        );
    }

    /// Two programs hash a text under keys of their own.
    #[test]
    fn programs_hash_under_their_own_keys() {
        let one = Names::new(KeyedState::from_entropy().unwrap(), Rc::default());
        let other = Names::new(KeyedState::from_entropy().unwrap(), Rc::default());
        assert_ne!(one.hash_text("a"), other.hash_text("a"));
        assert_ne!(one.table_key(), other.table_key());
        assert_eq!(one.intern("a"), other.intern("a"));
    }

    /// `find` gives what `intern` made and makes nothing.
    #[test]
    fn find_adds_no_name() {
        let names = Names::for_tests();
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
        let names = Names::for_tests();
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
        let names = Names::for_tests();
        for prefix in ["", crate::ast::INTERNAL_SYMBOL_NAME_PREFIX] {
            let slots: rustc_hash::FxHashSet<u32> = (0..512)
                .map(|i| {
                    names
                        .intern(&format!("{prefix}x{i}"))
                        .table_hash(names.table_key())
                        & 1023
                })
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
        let key = TableKey::for_tests();
        for stride in strides {
            let hashes: Vec<u32> = (0..512)
                .map(|i| Name::from_id((41 + i * stride) << 1).table_hash(key))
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
        let ast = crate::ast::Ast::for_tests();
        let module = |text: &str| crate::core::Symbol {
            flags: crate::flags::SymbolFlags::VALUE_MODULE,
            name: ast.names.intern(text),
            ..crate::core::Symbol::default()
        };
        assert!(module("\"pkg\"").is_external_module(&ast));
        assert!(!module("pkg").is_external_module(&ast));
    }
}
