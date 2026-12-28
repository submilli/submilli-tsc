// result: 0
// A parameter property over an accessor of a class the global scope renders as
// an interface beside a value (INT-132 (d), I-637): the instance's own property
// over the prototype's accessor.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class G extends RegExp {
  constructor(public global: boolean) {
    super("a");
  }
  inside(): boolean {
    return this.global;
  }
}
class D extends Temporal.PlainDate {
  constructor(public year: number, readonly month: number) {
    super(2020, 1, 2);
  }
  inside(): number {
    return this.year + this.month;
  }
}
function isGlobal(value: RegExp): boolean {
  return value.global;
}
function yearOf(value: Temporal.PlainDate): number {
  return value.year;
}
function main(): number {
  const g = new G(true);
  check(g.test("a") && g.source === "a", 1);
  const d = new D(5, 60);
  check(d.day === 2 && d.toString() === "2020-01-02", 2);
  check(g.global, 3);
  check(isGlobal(g) && g.inside(), 4);
  g.global = false;
  check(!g.global && !isGlobal(g), 5);
  check(d.year === 5 && d.month === 60, 6);
  check(yearOf(d) === 5 && d.inside() === 65, 7);
  d.year = 6;
  check(d.year === 6 && yearOf(d) === 6, 8);
  return failed;
}
