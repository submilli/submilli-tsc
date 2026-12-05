// result: 0
// A `new` of a value of a union of constructor types (INT-043, CD-015):
// whatever constructor the value holds constructs it, through
// TypeScript's union construct signature; by a parameter, a type
// parameter's bound, a value that is no binding, under `!`, narrowed, with
// arguments a constructor takes or leaves, and the callee before the
// arguments (388: a constructor that throws). (A generic member's type
// arguments, which JavaScript does not see, were `Map`'s: a class since
// SUB-489, INT-123, with no constructor value, so `typeof Map` is a
// class's constructor type, refused as a script's `typeof C` is, row
// `class-values`; no generic constructor value of the global scope is
// left.) A `RegExp` tells which
// constructor ran by its string; `in` and `String` of a `TextEncoder` are
// rows `in-inherited-member` and `host-object-tag`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function made(c: typeof TextEncoder | typeof TextDecoder): number {
  const v = new c();
  return typeof v === "object" && v !== null ? 1 : 0;
}
function pattern(c: typeof RegExp | typeof TextEncoder): string {
  return String(new c("x"));
}
function flagged(c: typeof RegExp | typeof TextEncoder): string {
  return String(new c("x", "g"));
}
function bound<C extends typeof RegExp | typeof TextEncoder>(c: C): string {
  return String(new c("b"));
}
function chosen(b: boolean): string {
  return String(new (b ? RegExp : TextEncoder)("c"));
}
function asserted(c: typeof RegExp | typeof TextEncoder | undefined): string {
  return String(new c!("a"));
}
function narrowed(c: typeof RegExp | typeof TextEncoder | string): string {
  if (typeof c === "string") {
    return c;
  }
  return String(new c("n"));
}
let order = "";
function pick(c: typeof RegExp | typeof TextEncoder): typeof RegExp | typeof TextEncoder {
  order = order + "callee,";
  return c;
}
function source(text: string): string {
  order = order + "argument,";
  return text;
}
function ordered(c: typeof RegExp | typeof TextEncoder): string {
  return String(new (pick(c))(source("y")));
}
function main(): number {
  check(made(TextEncoder) === 1, 1);
  check(made(TextDecoder) === 1, 2);
  check(pattern(RegExp) === "/x/", 3);
  check(pattern(TextEncoder) !== "/x/", 4);
  check(flagged(RegExp) === "/x/g", 5);
  check(flagged(TextEncoder) !== "/x/g", 6);
  check(bound(RegExp) === "/b/", 7);
  check(bound(TextEncoder) !== "/b/", 8);
  check(chosen(true) === "/c/", 9);
  check(chosen(false) !== "/c/", 10);
  check(asserted(RegExp) === "/a/", 11);
  check(narrowed(RegExp) === "/n/", 12);
  check(narrowed("s") === "s", 13);
  check(ordered(RegExp) === "/y/", 14);
  check(order === "callee,argument,", 15);
  order = "";
  check(ordered(TextEncoder) !== "/y/", 16);
  check(order === "callee,argument,", 17);
  return failed;
}
