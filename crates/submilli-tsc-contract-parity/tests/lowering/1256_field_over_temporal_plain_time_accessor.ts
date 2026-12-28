// result: 0
// A field over an accessor of `Temporal.PlainTime`, which the global scope renders as an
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
class Mine extends Temporal.PlainTime {
  minute = 50;
  inside(): number {
    return this.minute;
  }
  above(): number {
    return super.minute;
  }
  store(value: number): void {
    this.minute = value;
  }
}
class Below extends Mine {}
function through(value: Temporal.PlainTime): number {
  return value.minute;
}
function main(): number {
  const own = new Mine(3, 4);
  check(own.above() === 4, 1);
  check(own.toString() === "03:04:00", 2);
  check(Object.keys(own).join() === "minute", 3);
  check(own.minute === 50, 4);
  check(through(own) === 50, 5);
  check(own.inside() === 50, 6);
  own.minute = 60;
  check(own.minute === 60 && through(own) === 60, 7);
  own.store(50);
  check(own.minute === 50 && own.inside() === 50, 8);
  check(new Below(3, 4).minute === 50, 9);
  return failed;
}
