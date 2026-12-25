// result: 0
// A constructor's defaulted parameter property and optional one, a field
// initialized with an arrow function that updates `this`, called off the
// instance, a method that is a type guard, and `instanceof` of a value that
// may be `null` (INT-024, D-414).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Opt {
  count = 0;
  handler = (): number => ++this.count;
  constructor(public x: number = 5, public y?: number) {}
  isOpt(v: unknown): v is Opt { return v instanceof Opt; }
}
function main(): number {
  const a = new Opt();
  check(a.x === 5 && a.y === undefined, 1);
  const b = new Opt(1, 2);
  check(b.x === 1 && b.y === 2, 2);
  const h = a.handler;
  h(); h();
  check(a.count === 2, 3);
  check(a.isOpt(a) && a.isOpt(b) && !a.isOpt(3), 4);
  const v: unknown = b;
  check(a.isOpt(v) && v.x === 1, 5);
  const pick = (i: number): Opt | null => (i > 0 ? b : null);
  check(!(pick(0) instanceof Opt), 6);
  check(pick(1) instanceof Opt, 7);
  return failed;
}
