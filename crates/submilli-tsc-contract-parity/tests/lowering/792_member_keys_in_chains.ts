// result: 0
// A member of a built-in named by an element access in an optional chain
// (INT-077, I-470): a key of one literal type (`t?.[k]`, `k: "length"`)
// and a literal key (`t?.["length"]`), of an array, a string and a `Map`,
// each the member's value where the receiver is present and `undefined`
// where it is not; and a required field of an object type by such a key.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function arrayLength(t: number[] | undefined, k: "length"): number {
  return t?.[k] ?? -1;
}
function literalLength(t: number[] | undefined): number {
  return t?.["length"] ?? -1;
}
function stringLength(t: string | undefined, k: "length"): number {
  return t?.[k] ?? -1;
}
function mapSize(t: Map<string, number> | undefined, k: "size"): number {
  return t?.[k] ?? -1;
}
function field(t: { a: number } | undefined, k: "a"): number {
  return t?.[k] ?? -1;
}
function kept(t: number[] | undefined, k: "length"): unknown {
  return t?.[k];
}
function main(): number {
  check(arrayLength([1, 2], "length") === 2, 1);
  check(arrayLength(undefined, "length") === -1, 2);
  check(literalLength([1, 2, 3]) === 3 && literalLength(undefined) === -1, 3);
  check(stringLength("abcd", "length") === 4 && stringLength(undefined, "length") === -1, 4);
  const m = new Map<string, number>();
  m.set("a", 1);
  check(mapSize(m, "size") === 1 && mapSize(undefined, "size") === -1, 5);
  check(field({ a: 3 }, "a") === 3 && field(undefined, "a") === -1, 6);
  check(kept([1], "length") === 1 && kept(undefined, "length") === undefined, 7);
  return failed;
}
