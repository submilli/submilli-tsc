// result: 0
// Intrinsics read as values (INT-052): `JSON.parse`, `JSON.stringify` and
// `assert`, which the back end calls by their intrinsic, are each the
// function of the tree that calls it: the same value at every read, with
// the intrinsic's parameters.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function main(): number {
  const lines = ["1", "[2]", "\"x\""];
  check(JSON.stringify(lines.map(JSON.parse)) === "[1,[2],\"x\"]", 1);
  const stringify = JSON.stringify;
  check(stringify === JSON.stringify, 2);
  check(stringify({ a: [1] }) === "{\"a\":[1]}", 3);
  check(stringify([1], null, 1) === "[\n 1\n]", 4);
  const indent: number | string = lines.length > 5 ? 2 : "--";
  check(stringify([1], undefined, indent) === "[\n--1\n]", 5);
  const parse = JSON.parse;
  check(parse("3") === 3, 6);
  const byKey = JSON["parse"];
  check(byKey === parse && byKey("[4]") !== null, 8);
  // (An assertion is called by a name of a written type, TS2775: PRF-134.)
  const ok: typeof assert = assert;
  ok(true);
  ok(lines.length === 3, "three lines");
  check(typeof ok === "function", 7);
  return failed;
}
