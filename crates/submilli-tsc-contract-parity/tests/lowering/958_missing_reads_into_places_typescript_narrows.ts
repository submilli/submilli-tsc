// result: 0
// Row `missing-read-storage` (INT-141, O-137): a read that may find no
// value stored into a place TypeScript narrows to `T` by the store whose
// declared type names `undefined` (a global, a parameter, its written
// default, a local a closure captures, a member or an element TypeScript
// narrows) is stored as `undefined`, and a later read of the place the
// store reaches is checked: at `??`, `===`, `!`, `typeof`, a test, an
// argument whose parameter takes `undefined`, or a local that holds it
// (a read used at `T` there is the rule's error, STC0041: tests in
// `lowering_stored_reads`). A logical assignment of a local that holds a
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
let G_or: number | undefined = 0;
let G_nullish: number | undefined = 0;
let G_and: number | undefined = 0;
let G_argument: number | undefined = 0;
let G_held: number | undefined = 0;
let G_not: number | undefined = 0;
function global(xs: number[]): number {
  G = xs[5];
  return G ?? 1;
}
function globalOr(xs: number[]): number {
  G_or = 0;
  G_or ||= xs[5];
  return G_or ?? 2;
}
function globalNullish(xs: number[]): number {
  G_nullish = undefined;
  G_nullish ??= xs[5];
  return G_nullish === undefined ? 3 : G_nullish;
}
function globalAnd(xs: number[]): number {
  G_and = 1;
  G_and &&= xs[5];
  return typeof G_and === "number" ? G_and : 4;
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
  return h.v ?? 6;
}
function fieldTest(xs: number[]): number {
  const h = new H();
  h.v = xs[5];
  if (h.v !== undefined) {
    return h.v;
  }
  return 7;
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
function capturedAssigned(xs: number[]): number {
  let n: number | undefined = 0;
  const g = (): number | undefined => n;
  n = xs[5];
  return (g() ?? 2) + (n ?? 1);
}
function passes(v: number | undefined): number {
  return v === undefined ? 8 : v;
}
function argument(xs: number[]): number {
  G_argument = xs[5];
  return passes(G_argument);
}
function heldLocal(xs: number[]): number {
  G_held = xs[5];
  const v = G_held;
  return v ?? 9;
}
function notTest(xs: number[]): number {
  G_not = xs[5];
  return !G_not ? 10 : 11;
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
  check(global([]) === 1, "a global");
  check(global([0, 0, 0, 0, 0, 5]) === 5, "a global present");
  check(globalOr([]) === 2, "a global's ||=");
  check(globalNullish([]) === 3, "a global's ??=");
  check(globalAnd([]) === 4, "a global's &&=");
  check(parameter([], 3) === 1, "a parameter");
  check(annotatedDefault([]) === 1, "an annotated parameter's default");
  check(annotatedDefault([], 4) === 4, "an annotated parameter's default not taken");
  check(field([]) === 6, "a field");
  check(fieldTest([]) === 7, "a field tested");
  check(element([], 0) === 3, "an element by a name");
  check(captured([]) === 3, "a captured annotated local");
  check(captured([0, 0, 0, 0, 0, 7]) === 14, "a captured annotated local present");
  check(capturedAssigned([]) === 3, "a captured local assigned");
  check(argument([]) === 8, "an argument");
  check(heldLocal([]) === 9, "a local holding it");
  check(notTest([]) === 10, "a ! test");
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
