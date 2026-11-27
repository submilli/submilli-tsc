// throws: TypeError
// `(x?.h.at!)?.(1)` where `x` is `undefined` (INT-084, D-502, I-396): the
// inner chain gives `undefined`, which the `!` asserts present and throws
// a `TypeError` (O-42: Submilli checks `x!` where JavaScript erases it and
// gives `undefined`).
type H = { at?: (i: number) => unknown; push(x: number): number };
function tested(x: { h: H } | undefined): unknown {
  return (x?.h.at!)?.(1);
}
function main(): string {
  return String(tested(undefined));
}
