// result: 0
// Intersections that stay intersections (CD-004, `Type::Intersection`):
// of two type parameters, a branded string (`string & { ... }`, used as a
// string) and `string & {}`, which keeps a union of literals open.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function both<T, U>(a: T & U): T & U {
  return a;
}
type Text = string & { readonly length: number };
function keepText(t: Text): Text {
  return t;
}
type Mode = "on" | "off" | (string & {});
function mode(m: Mode): string {
  return m;
}
function main(): number {
  check(both<number, number>(3) === 3, 1);
  check(both<string, Text>("ab") === "ab", 2);
  check(keepText("abc") === "abc", 3);
  check(JSON.stringify(keepText("q")) === "\"q\"", 4);
  check(mode("on") === "on", 5);
  check(mode("dim") === "dim", 6);
  return failed;
}
