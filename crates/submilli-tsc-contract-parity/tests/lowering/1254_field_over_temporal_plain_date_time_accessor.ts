// result: 0
// A field over an accessor of `Temporal.PlainDateTime`, which the global scope renders as an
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
class Mine extends Temporal.PlainDateTime {
  hour = 50;
  inside(): number {
    return this.hour;
  }
  above(): number {
    return super.hour;
  }
  store(value: number): void {
    this.hour = value;
  }
}
class Below extends Mine {}
function through(value: Temporal.PlainDateTime): number {
  return value.hour;
}
function main(): number {
  const own = new Mine(2020, 1, 2, 3);
  check(own.above() === 3, 1);
  check(own.toString() === "2020-01-02T03:00:00", 2);
  check(Object.keys(own).join() === "hour", 3);
  check(own.hour === 50, 4);
  check(through(own) === 50, 5);
  check(own.inside() === 50, 6);
  own.hour = 60;
  check(own.hour === 60 && through(own) === 60, 7);
  own.store(50);
  check(own.hour === 50 && own.inside() === 50, 8);
  check(new Below(2020, 1, 2, 3).hour === 50, 9);
  return failed;
}
