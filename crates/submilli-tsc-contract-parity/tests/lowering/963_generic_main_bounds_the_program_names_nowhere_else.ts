// result: 0 0 0
// A generic `main` whose bounds are types nothing else of the program
// tests (INT-009, upstream's fixture `generic_main_bound.ts`): the entry
// call passes each type parameter its bound, or `unknown` where it has
// none or the bound names another type parameter, and the back end builds
// the type argument's descriptor from the bound's runtime test, which the
// tree records as a generic call's type argument's
// (`record_entry_type_arguments`). An object, a recursive alias, a map of
// itself, a set of objects, a class instance, a bound of a generic
// function type, and one that names another type parameter.
type Pair = { pairLeft: number; pairRight: string };
interface Nested {
  outer: { inner: number };
}
type Tree = { label: string; kids: Tree[] };
type Index = Map<string, Index>;
class Box<T> {
  constructor(public value: T) {}
}
function main<
  T extends Pair,
  U extends Nested,
  V extends string,
  W extends Tree,
  X extends Index,
  Y extends { tags: Set<{ tagName: string }> },
  Z extends Box<{ boxed: number }>,
  A,
  B extends { f: <Q>(q: Q) => Q },
  C extends { held: A },
>(): string {
  const box = new Box<T[]>([]);
  const trees: W[] = [];
  const indexes: X[] = [];
  return `${box.value.length} ${trees.length} ${indexes.length}`;
}
