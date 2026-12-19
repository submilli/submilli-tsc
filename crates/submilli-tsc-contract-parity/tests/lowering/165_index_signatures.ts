// result: 0
// console: 2
// An object type with a `string` and a `number` index signature of
// different values (CD-013, `more_indexes`), and an interface with both,
// in the signatures of functions held as values and called through a
// generic function. (No construct the lowering accepts yet makes a value
// of such a type: an object literal and `o[k]` are INT-019's; the typed
// AST is tested in `tests/lowering_types.rs`.)
interface Table {
  [name: string]: string | number | undefined;
  [index: number]: string | undefined;
}
function size(t: Table): number {
  return Object.keys(t).length;
}
// (PRF-020, D-933) the wider index signatures are `readonly`: a `Table` holds
// at a read-only wider index, not at a writable one.
function text(t: {
  readonly [name: string]: string | number | boolean | undefined;
  readonly [index: number]: string | undefined;
}): string {
  return JSON.stringify(t);
}
function keep(t: Table): Table {
  return t;
}
function arity<F extends (t: Table) => unknown>(f: F, n: number): number {
  return n;
}
function main(): number {
  const counter: (t: Table) => number = size;
  const shown: (t: Table) => string = text;
  const kept: (t: Table) => Table = keep;
  console.log(arity(counter, 1) + arity(shown, 1));
  return arity(kept, 0);
}
