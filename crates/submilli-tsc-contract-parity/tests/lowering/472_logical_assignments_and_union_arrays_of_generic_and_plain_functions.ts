// result: 1|1|0|2|1
// A `??=` of a generic function at a union of a generic and a plain
// function's types, of a local and of a property (INT-050's review, round
// 3), and an array literal of them at a union of that array and another
// array type: each value as it is.
function g<T>(s: readonly string[], x: T): T {
  return x;
}
function h(s: readonly string[], x: number): number {
  return x;
}
type GH = typeof g | typeof h;
function pick(xs: GH[] | number[]): number {
  return xs.length;
}
function main(): string {
  let m: GH | undefined = undefined;
  m ??= g;
  const o: { m: GH | undefined } = { m: undefined };
  o.m ??= g;
  let kept: GH | undefined = h;
  kept ??= g;
  const a: GH[] | number[] = [g, h];
  const first = a[0];
  return [
    m === g ? 1 : 0,
    o.m === g ? 1 : 0,
    kept === g ? 1 : 0,
    pick([g, h]),
    typeof first === "number" ? 0 : first === g ? 1 : 0,
  ].join("|");
}
