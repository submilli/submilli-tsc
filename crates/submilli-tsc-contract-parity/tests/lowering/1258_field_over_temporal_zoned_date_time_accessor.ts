// result: 0
// A field over an accessor of `Temporal.ZonedDateTime`, which the global scope renders as an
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
class Mine extends Temporal.ZonedDateTime {
  epochMilliseconds = 50;
  inside(): number {
    return this.epochMilliseconds;
  }
  above(): number {
    return super.epochMilliseconds;
  }
  store(value: number): void {
    this.epochMilliseconds = value;
  }
}
class Below extends Mine {}
function through(value: Temporal.ZonedDateTime): number {
  return value.epochMilliseconds;
}
function main(): number {
  const own = new Mine(1000000n, "UTC");
  check(own.above() === 1, 1);
  check(own.toString() === "1970-01-01T00:00:00.001+00:00[UTC]", 2);
  check(Object.keys(own).join() === "epochMilliseconds", 3);
  check(own.epochMilliseconds === 50, 4);
  check(through(own) === 50, 5);
  check(own.inside() === 50, 6);
  own.epochMilliseconds = 60;
  check(own.epochMilliseconds === 60 && through(own) === 60, 7);
  own.store(50);
  check(own.epochMilliseconds === 50 && own.inside() === 50, 8);
  check(new Below(1000000n, "UTC").epochMilliseconds === 50, 9);
  return failed;
}
