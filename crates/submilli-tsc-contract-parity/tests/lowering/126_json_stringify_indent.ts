// result: 0
// `JSON.stringify` with its replacer (`null` or `undefined`) and its
// indent, a number or a string.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function id<T>(x: T): T {
  return x;
}
function main(): number {
  const parts = "a,b".split(",");
  check(JSON.stringify(parts, null) === "[\"a\",\"b\"]", 1);
  check(JSON.stringify(parts, null, 1) === "[\n \"a\",\n \"b\"\n]", 2);
  check(JSON.stringify(parts, undefined, "--") === "[\n--\"a\",\n--\"b\"\n]", 3);
  check(JSON.stringify(1, null, 2) === "1", 4);
  check(JSON.stringify(parts, null, 0) === "[\"a\",\"b\"]", 5);
  check(JSON.stringify(null) === "null", 6);
  return failed;
}
