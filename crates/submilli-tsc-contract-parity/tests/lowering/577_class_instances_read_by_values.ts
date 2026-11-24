// result: 0
// A class's instance read by what takes any value (INT-024, D-414): through
// a generic function, in an array's callbacks, by `typeof`, `in` and `===`
// of the same object, by a destructuring pattern; an optional field read
// and written.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class P {
  opt?: string;
  constructor(public x: number, public y: number) {}
  dist(other: P): number { return Math.abs(this.x - other.x) + Math.abs(this.y - other.y); }
}
function id<T>(v: T): T { return v; }
function main(): number {
  const p = new P(1, 2);
  const q = id(new P(4, 6));
  check(p.dist(q) === 7, 1);
  check(p.opt === undefined, 2);
  p.opt = "s";
  check(p.opt === "s", 3);
  const ps = [p, q];
  check(ps.map((e) => e.x).join(",") === "1,4", 4);
  check(ps.filter((e) => e.y > 3).length === 1, 5);
  check(typeof p === "object", 6);
  check(p === ps[0] && p !== q, 7);
  check("x" in p, 8);
  const { x, y } = q;
  check(x === 4 && y === 6, 9);
  return failed;
}
