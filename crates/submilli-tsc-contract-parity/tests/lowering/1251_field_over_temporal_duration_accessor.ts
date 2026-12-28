// result: 0
// A field over an accessor of `Temporal.Duration`, which the global scope renders as an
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
class Mine extends Temporal.Duration {
  days = 50;
  inside(): number {
    return this.days;
  }
  above(): number {
    return super.days;
  }
  store(value: number): void {
    this.days = value;
  }
}
class Below extends Mine {}
function through(value: Temporal.Duration): number {
  return value.days;
}
function main(): number {
  const own = new Mine(0, 0, 0, 1, 2);
  check(own.above() === 1, 1);
  check(own.toString() === "P1DT2H", 2);
  check(Object.keys(own).join() === "days", 3);
  check(own.days === 50, 4);
  check(through(own) === 50, 5);
  check(own.inside() === 50, 6);
  own.days = 60;
  check(own.days === 60 && through(own) === 60, 7);
  own.store(50);
  check(own.days === 50 && own.inside() === 50, 8);
  check(new Below(0, 0, 0, 1, 2).days === 50, 9);
  return failed;
}
