// result: 2|4
// A `case null` or `case undefined` of a `switch` whose discriminant is a
// number or a boolean (row `switch-nullish-case-unboxed`, SUB-2459, I-285:
// the module the back end emitted failed to load until `465e9495`,
// INT-091's re-pin): JavaScript takes no such case.
function sw(x: number): number {
  switch (x) {
    case null:
      return 1;
    case undefined:
      return 3;
    default:
      return 2;
  }
}
function sb(x: boolean): number {
  switch (x) {
    case null:
      return 1;
    default:
      return 4;
  }
}
function main(): string {
  return [sw(5), sb(true)].join("|");
}
