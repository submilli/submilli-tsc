// result: 0
// A method read as a value where the value decides it (INT-052): a
// string's `at` is its built-in, an object's is its field, which may be
// absent; a number held at an interface of the script reads its `toFixed`
// off its prototype; a key that names `push` or `length` of an array reads
// the method or the length. Each read is only tested, and the narrowed
// call calls what the value holds.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type At = { at?: (i: number) => string | undefined };
function has(x: string | At): boolean {
  if (x.at) {
    return true;
  }
  return false;
}
function first(x: string | At): string {
  if (x.at) {
    return x.at(0) ?? "u";
  }
  return "none";
}
function firstAnd(x: string | At): string {
  return (x.at && x.at(1)) ?? "none";
}
interface HasFixed {
  toFixed(d: number): string;
}
function fixedKind(h: HasFixed): string {
  return typeof h.toFixed;
}
function kind(xs: number[], k: "length" | "push"): string {
  return typeof xs[k];
}
function tag(x: string | number): string {
  return typeof x.toString;
}
function main(): number {
  check(has("ab"), 1);
  check(!has({}), 2);
  check(has({ at: (i) => "o" }), 3);
  check(first("ab") === "a", 4);
  check(first({}) === "none", 5);
  check(first({ at: (i) => "o" + i }) === "o0", 6);
  check(firstAnd("ab") === "b", 7);
  check(firstAnd({}) === "none", 8);
  check(fixedKind(1.5) === "function", 9);
  check(fixedKind({ toFixed: (d: number) => "x" }) === "function", 10);
  check(kind([1], "length") === "number", 11);
  check(kind([1], "push") === "function", 12);
  check(tag("a") === "function" && tag(1) === "function", 13);
  return failed;
}
