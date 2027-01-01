//! What the rows' notes say (`rows`): why each row rejects what TypeScript
//! accepts, and what to write instead.

pub(super) const ARRAY_INVARIANCE: &str = "array-invariance";
pub(super) const WRITABLE_MEMBER_INVARIANCE: &str = "writable-member-invariance";
pub(super) const OPTIONAL_MEMBER_WIDTH: &str = "optional-member-width";
pub(super) const NOMINAL_ENUMS: &str = "nominal-enums";
pub(super) const EMPTY_OBJECT_TYPE: &str = "empty-object-type";
pub(super) const ROUTED_PRIMITIVE_VIEW: &str = "routed-primitive-view";
pub(super) const NOMINAL_METHOD_INTERFACES: &str = "nominal-method-interfaces";
pub(super) const NOMINAL_CLASSES: &str = "nominal-classes";
pub(super) const GUARD_FALSE_BRANCH: &str = "guard-false-branch";
pub(super) const INDEX_VARIANCE: &str = "index-variance";
pub(in crate::hints) const SHARED_TYPE_PARAMETER_ASSIGNMENT: &str =
    "shared-type-parameter-assignment";

/// [`ARRAY_INVARIANCE`] of a value that holds a `[]` with no type of its own.
pub(super) const EMPTY_ARRAY_REPAIR: &str = "TypeScript gives the type `never[]` to a `[]` for which none is written, and each function that takes it may put elements of its own type in: declare the type where the `[]` is written (`const o: { xs: string[] } = { xs: [] }`), so that each use of it has the same one";

/// [`repair_of`] row [`ARRAY_INVARIANCE`] of what is read of an array that is written empty.
pub(super) const EMPTY_ARRAY_READ: &str = "an array written empty with no type (`[]`) holds what every place that takes it may add, and the error names that type: read it at that type and test an element before use (`typeof x === \"string\"`), or declare one type for the array where it is made";

/// Why the row `row` rejects what TypeScript accepts, and what to write;
/// `None` of a row whose own hint says it.
pub(super) fn repair_of(row: &str) -> Option<&'static str> {
    Some(match row {
        ARRAY_INVARIANCE => {
            "an array may be written through each type it is held at, so an array of one element type is not one of a wider type: pass a copy (`[...xs]`), take a `readonly T[]` where the array is only read, or declare the array with the wider element type where it is made"
        }
        WRITABLE_MEMBER_INVARIANCE => {
            "a member may be written through each type its object is held at, so its two types must be the same: declare the value with the wider type where it is made, pass a copy (`{ ...value }`), or make the member `readonly` in the type that only reads it"
        }
        OPTIONAL_MEMBER_WIDTH => {
            "the value may hold a member that its type does not list, of another type than the optional one here: declare the value with this type where it is made, or pass a copy that writes the member"
        }
        INDEX_VARIANCE => {
            "a key may be written through each type the object is held at, so the values' types must be the same: pass a copy (`{ ...value }`), or take a `Readonly<Record<K, V>>` where the object is only read"
        }
        "readonly-member-view" => {
            "the member is `readonly` in the value's type and may be written through this one: make it `readonly` here too, or build an object of its own"
        }
        NOMINAL_ENUMS => {
            "an enum's type takes the enum's members alone, no number: write the member by its name, or cast a number that is one of its values (`n as E`)"
        }
        EMPTY_OBJECT_TYPE => {
            "`{}` holds a number, a string or a boolean too: declare the value `object`, or test it first (`typeof v === \"object\"`)"
        }
        ROUTED_PRIMITIVE_VIEW => {
            "`{}` holds a number, a string or a boolean too, which has no members to read by a key: declare the value with this type where it is made (`const env: Record<string, string> = {}`), or test it first with a guard to this type (`(v: unknown): v is Record<string, string> => typeof v === \"object\" && v !== null && Object.values(v).every((e) => typeof e === \"string\")`); as a type argument or a type parameter's default, write the record's type for `{}` (`<T extends Record<string, unknown> = Record<string, unknown>>`)"
        }
        "method-parameter-variance" => {
            "a method is called through this type with every value its parameter's type names: declare the parameter with that type, and narrow it in the method"
        }
        "callback-return-variance" => {
            "the callback's result is read as the type declared here: return a value of that type from it"
        }
        "rest-and-overrides" => {
            "a function type with a rest parameter takes only a function that declares a rest parameter at the same place, as the runtime passes the arguments in one array: write `(...args: T[]) => …`, or a function that calls this one (`(...args: [number, number]) => f(...args)`)"
        }
        NOMINAL_CLASSES => {
            "a class's type takes only instances of the class and of the classes that extend it, whatever their members: construct one, extend the class, or declare the place with an interface of the members it reads"
        }
        NOMINAL_METHOD_INTERFACES => {
            "an interface with a method takes an object made as one: write the object literal where the interface is expected, declare the variable that holds it with the interface, or implement the interface with a class"
        }
        SHARED_TYPE_PARAMETER_ASSIGNMENT => {
            "the function is of the type parameter of the function around it, not of one of its own: give it its own (`<U,>(y: U): U => y`), or declare the place with a function type of no type parameters"
        }
        "relation-depth" => {
            "the types nest deeper than 100 levels, past which TypeScript does not compare them: name a level with an interface, or nest less"
        }
        "overload-type-parameter-erasure" => {
            "the implementation is called with each value the overload's type parameter may hold: declare its parameter with the type parameter's constraint"
        }
        "primitive-weak-comparability" => {
            "a primitive has none of the members the other type declares, so the two are never equal: compare values of one type, or test with `typeof`"
        }
        "branded-primitive-object-view" => {
            "a brand's members are not there at run time, so a branded primitive is no object: declare the place with the brand itself or its primitive"
        }
        _ => return None,
    })
}

/// The codes of a class or an interface that differs from what it extends or
/// implements.
const HERITAGE_CODES: [i32; 6] = [2415, 2416, 2417, 2420, 2430, 2720];

/// [`repair_of`] the row `row` where the error of `code` is of a class or an
/// interface against what it extends or implements: there is no value to copy.
pub(super) fn heritage_repair_of(code: i32, row: &str) -> Option<&'static str> {
    if !HERITAGE_CODES.contains(&code) {
        return None;
    }
    match row {
        ARRAY_INVARIANCE | WRITABLE_MEMBER_INVARIANCE | OPTIONAL_MEMBER_WIDTH => Some(
            "the member may be written through this type and through the one it extends or implements, so its two types must be the same: declare it here with the type it has there, or make it `readonly` there",
        ),
        "readonly-member-view" => Some(
            "the member is only read here and may be written through the type this one extends or implements: make it writable here (a setter beside its getter, or no `readonly`), or make it `readonly` there",
        ),
        _ => None,
    }
}
