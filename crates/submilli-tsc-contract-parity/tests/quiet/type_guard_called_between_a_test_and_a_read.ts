// A type guard of the script called between a test of a global and a
// read of it (INT-036): the guard assigns nothing, so the narrowing holds
// at run time; the other side of `narrowing-across-own-calls`' test of
// what a called function writes.
let g: string | number = "abc";
function isText(x: unknown): x is string {
  return typeof x === "string";
}
function f(v: unknown): number {
  if (typeof g === "string") {
    if (isText(v)) {
      return g.length + v.length - 1;
    }
    return g.length;
  }
  return -1;
}
function main(): string {
  return String(f("a"));
}
