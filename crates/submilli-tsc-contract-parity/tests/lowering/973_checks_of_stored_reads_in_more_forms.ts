// result: 0
// Row `missing-read-storage` (INT-141, D-780): checks of a place a store
// of a read that may find no value reaches, in the forms the rule takes
// as checks: in parentheses, through a store whose target is
// `G_asserted!`, of a place of a wider union (read from the place at
// `T | undefined`), the base of `?.`, a `switch` with a `default`,
// `while`, `for`, `||`, `&&` in a test, an annotated local that holds
// it, and a module-level constant read in a closure; an element by an
// assigned variable's key, which TypeScript does not narrow, takes the
// stored read as a place whose type names `undefined`; an element by a
// parameter's key, which it does, and an exported binding are checked as
// other places.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
let G: number | undefined = 0;
let G_test: number | undefined = 0;
let G_asserted: number | undefined = 0;
let G_switched: number | undefined = 0;
let G_looped: number | undefined = 0;
let G_ored: number | undefined = 0;
let G_anded: number | undefined = 0;
let G_holder: number | undefined = 0;
let G_element: number | undefined = 0;
let S: number | string | undefined = 0;
let A: number[] | undefined = [];
const XS: number[] = [];
const C: number | undefined = XS[5];
const fromConst = (): number => C ?? 1;
function parenthesized(xs: number[]): number {
  G = xs[5];
  return (G) ?? 1;
}
function parenthesizedTest(xs: number[]): number {
  G_test = xs[5];
  if ((G_test)) return 2;
  const v = (G_test);
  return v ?? 3;
}
function asserted(xs: number[]): number {
  G_asserted! = xs[5];
  return G_asserted ?? 4;
}
function wider(xs: number[]): number | string {
  S = xs[5];
  return S ?? 5;
}
function array(xss: number[][]): number {
  A = xss[5];
  return A?.length ?? 6;
}
function switched(xs: number[]): number {
  G_switched = xs[5];
  switch (G_switched) {
    case 1:
      return 1;
    default:
      return 7;
  }
}
function looped(xs: number[]): number {
  G_looped = xs[5];
  let n = 0;
  while (G_looped) {
    n++;
    G_looped = undefined;
  }
  for (; G_looped; ) {
    n++;
  }
  return n + 8;
}
function ored(xs: number[]): number {
  G_ored = xs[5];
  return G_ored || 9;
}
function anded(xs: number[]): number {
  G_anded = xs[5];
  return G_anded && G_anded > 0 ? 1 : 10;
}
function annotatedHolder(xs: number[]): number {
  G_holder = xs[5];
  const v: number | undefined = G_holder;
  return v ?? 11;
}
function elementByVariableKey(xs: number[]): number {
  G_element = xs[5];
  const ys: (number | undefined)[] = [0, 0];
  let i = 0;
  i = 1;
  ys[i] = G_element;
  return ys[i] ?? 12;
}
function elementByParameterKey(xs: number[], i: number): number {
  const ys: (number | undefined)[] = [0, 0];
  ys[i] = xs[5];
  return ys[i] ?? 13;
}
export let E: number | undefined = 0;
function exported(xs: number[]): number {
  E = xs[5];
  return E ?? 14;
}
function main(): number {
  check(fromConst() === 1, "a constant read in a closure");
  check(parenthesized([]) === 1, "a parenthesized check");
  check(parenthesizedTest([]) === 3, "a parenthesized test and a holding local");
  check(asserted([]) === 4, "a store through `!`");
  check(wider([]) === 5, "a place of a wider union");
  check(array([]) === 6, "?. on a stored read");
  check(switched([]) === 7, "a switch with a default");
  check(looped([]) === 8, "while and for tests");
  check(ored([]) === 9, "||");
  check(anded([]) === 10, "&& in a test");
  check(annotatedHolder([]) === 11, "an annotated holding local");
  check(elementByVariableKey([]) === 12, "an element by a key TypeScript does not match");
  check(elementByParameterKey([], 1) === 13, "an element by a parameter's key");
  check(exported([]) === 14, "an exported binding");
  return failures;
}
