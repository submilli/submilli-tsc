// result: 0
// A pattern's computed key of several names off a generic intersection
// with a class's instance (`T & RegExp`, `T & D` of a script class), and
// the element `m[k]` of one (`T & Set<number>`) (INT-123's rust review,
// round 5): each name's member read off the class.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class D {
  size = 1;
  tag = "d";
}
function regexp<T>(m: T & RegExp, k: "lastIndex" | "source"): string {
  const { [k]: v } = m;
  return String(v);
}
function script<T>(m: T & D, k: "size" | "tag"): string {
  const { [k]: v } = m;
  return String(v);
}
function assigned<T>(m: T & D, k: "size" | "tag"): string {
  let v: unknown;
  ({ [k]: v } = m);
  return String(v);
}
function kinds<T>(m: T & Set<number>, k: "size" | "has"): string {
  return typeof m[k];
}
function main(): number {
  const r = /a+/g;
  r.lastIndex = 2;
  check(regexp<{}>(r, "source") === "a+", 1);
  check(regexp<{}>(r, "lastIndex") === "2", 2);
  check(script<{}>(new D(), "tag") === "d", 3);
  check(script<{}>(new D(), "size") === "1", 4);
  check(assigned<{}>(new D(), "tag") === "d", 5);
  const s = new Set<number>([1]);
  check(kinds<{}>(s, "size") === "number", 6);
  check(kinds<{}>(s, "has") === "function", 7);
  return failed;
}
