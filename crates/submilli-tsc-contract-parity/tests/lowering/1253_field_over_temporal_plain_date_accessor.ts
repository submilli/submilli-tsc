// result: 0
// A field over an accessor of `Temporal.PlainDate`, which the global scope renders as an
// interface's property (INT-132 (d), I-637): the instance's own property over
// the prototype's accessor, read, written, through the base's type and inside
// a method.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Mine extends Temporal.PlainDate {
  day = 50;
  inside(): number {
    return this.day;
  }
  above(): number {
    return super.day;
  }
  store(value: number): void {
    this.day = value;
  }
}
class Below extends Mine {}
function through(value: Temporal.PlainDate): number {
  return value.day;
}
function main(): number {
  const own = new Mine(2020, 1, 2);
  check(own.above() === 2, 1);
  check(own.toString() === "2020-01-02", 2);
  check(Object.keys(own).join() === "day", 3);
  check(own.day === 50, 4);
  check(through(own) === 50, 5);
  check(own.inside() === 50, 6);
  own.day = 60;
  check(own.day === 60 && through(own) === 60, 7);
  own.store(50);
  check(own.day === 50 && own.inside() === 50, 8);
  check(new Below(2020, 1, 2).day === 50, 9);
  return failed;
}
