// result: 0
// Row `missing-value` (INT-010, D-768): a read that may find no value
// stored into a place TypeScript narrows to `T` by the store (a global, a
// parameter, its default, a local a closure captures, a member or an
// element TypeScript narrows) throws `MissingValueError` there, as nothing
// would test a later read of the place at `T`, until row
// `missing-read-storage` (INT-141) keeps `undefined` in it and makes the
// narrowed read an error. A logical assignment of a local that holds a
// read takes the missing value as its store (D-767).
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
function throwsMissing(f: () => void): boolean {
  try {
    f();
  } catch (e) {
    return e instanceof Error && e.name === "MissingValueError";
  }
  return false;
}
let G: number | undefined = 0;
function global(xs: number[]): number {
  G = xs[5];
  return G ?? 1;
}
function globalOr(xs: number[]): number {
  G ||= xs[5];
  return G;
}
function parameter(xs: number[], p: number | undefined): number {
  p = xs[5];
  return p ?? 1;
}
function annotatedDefault(xs: number[], p: number | undefined = xs[5]): number {
  return p ?? 1;
}
class H {
  v: number | undefined = 0;
}
function field(xs: number[]): number {
  const h = new H();
  h.v = xs[5];
  return h.v;
}
function element(xs: number[], i: number): number {
  const a: (number | undefined)[] = [0];
  a[i] = xs[5];
  return a[i] ?? 3;
}
function captured(xs: number[]): number {
  let n: number | undefined = xs[5];
  const g = (): number | undefined => n;
  return (g() ?? 2) + (n ?? 1);
}
function localOr(xs: number[]): number {
  let n: number | undefined = 0;
  n ||= xs[5];
  return n === undefined ? 1 : 2;
}
function localNullish(xs: number[]): number {
  let n: number | undefined = undefined;
  n ??= xs[5];
  return n ?? 9;
}
function heldOr(xs: number[]): number {
  let v = xs[0];
  v ||= xs[5];
  return v === undefined ? 1 : 2;
}
function heldOrUsed(xs: number[]): number {
  let v = xs[0];
  v ||= xs[5];
  return v + 1;
}
function localAnd(xs: number[]): number {
  let n: number | undefined = 1;
  n &&= xs[5];
  return n === undefined ? 1 : 2;
}
function nullishRight(xs: number[], a: number | undefined): number {
  let n: number | undefined = 0;
  n = a ?? xs[5];
  return n === undefined ? 1 : 2;
}
function destructuredElement(xs: number[]): number {
  let v: number | undefined;
  [v] = xs;
  return v ?? 7;
}
function destructuredKey(r: Record<string, number>): number {
  let v: number | undefined;
  ({ q: v } = r);
  return v ?? 7;
}
function main(): number {
  check(throwsMissing(() => { global([]); }), "a global");
  check(throwsMissing(() => { globalOr([]); }), "a global's ||=");
  check(throwsMissing(() => { parameter([], 3); }), "a parameter");
  check(throwsMissing(() => { annotatedDefault([]); }), "an annotated parameter's default");
  check(annotatedDefault([], 4) === 4, "an annotated parameter's default not taken");
  check(throwsMissing(() => { field([]); }), "a field");
  check(throwsMissing(() => { element([], 0); }), "an element by a name");
  check(throwsMissing(() => { captured([]); }), "a captured annotated local");
  check(captured([0, 0, 0, 0, 0, 7]) === 14, "a captured annotated local present");
  check(localOr([]) === 1, "||= of an annotated local");
  check(localNullish([]) === 9, "??= of an annotated local");
  check(heldOr([0]) === 1, "||= of a local holding a read");
  check(throwsMissing(() => { heldOrUsed([0]); }), "a local holding a ||= read used at its type");
  check(heldOrUsed([0, 0, 0, 0, 0, 5]) === 6, "a local holding a present ||= read");
  check(localAnd([]) === 1, "&&= of an annotated local");
  // `??`'s value carries its right operand's missing value, as a
  // conditional's (D-777; `||`'s and `&&`'s outside a test do not, D-767).
  check(nullishRight([], undefined) === 1, "?? as an assignment's value");
  check(nullishRight([], 5) === 2, "?? as an assignment's value, left present");
  // A destructuring assignment into a local whose type names `undefined`
  // writes it a read's value: a `??` on it keeps its fallback.
  check(destructuredElement([]) === 7 && destructuredElement([2]) === 2, "a destructured element");
  check(destructuredKey({}) === 7 && destructuredKey({ q: 2 }) === 2, "a destructured key");
  return failures;
}
