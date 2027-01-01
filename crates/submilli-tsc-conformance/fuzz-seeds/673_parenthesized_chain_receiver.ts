// result: 6undefined|6undefined|6|6undefined|6|2,undefined,3
// A call's `?.` of a member that ends a chain of its own in parentheses
// (INT-073, I-346): JavaScript's parentheses keep the reference, so the
// call passes `x.h` as `this` (which an array's built-in `at` reads), and
// where the inner chain finds no value the call gives `undefined`; under
// a `satisfies` too, and a cast to another type, which JavaScript erases
// (I-340); a member that is not optional under a `satisfies` or a cast.
type H = { at?: (i: number) => unknown; push(x: number): number };
function t(x: { h: H } | undefined): string { return String((x?.h.at)?.(1)); }
function s(x: { h: H } | undefined): string { return String((x?.h.at satisfies unknown)?.(1)); }
function c(x: { h: H } | undefined): string { return String((x?.h.at as ((i: number) => unknown) | undefined)?.(1)); }
function d(x: H): string { return String((x.at as ((i: number) => unknown) | undefined)?.(1)); }
type F = (i: number) => number;
function e(x: { at: F } | undefined): unknown { return (x?.at satisfies unknown)?.(1); }
interface M { m(): number }
function k(x: M | undefined): unknown { return (<(() => number) | undefined>x?.m)?.(); }
function main(): string {
  const arr: H = [5, 6];
  return [
    t({ h: arr }) + t(undefined),
    s({ h: arr }) + s(undefined),
    String((arr.at)?.(1)),
    c({ h: arr }) + c(undefined),
    d(arr),
    [e({ at: (i: number) => i + 1 }), e(undefined), k({ m: () => 3 })].map(String).join(","),
  ].join("|");
}
