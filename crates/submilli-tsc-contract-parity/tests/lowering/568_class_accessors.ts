// result: 0
// A class's accessors (INT-024, D-414): a getter and a setter of one
// name, a getter alone, a setter that writes a field, read and written
// from outside and through `this`, with compound assignments.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Temperature {
  private celsius: number = 0;
  reads: number = 0;
  get fahrenheit(): number {
    this.reads += 1;
    return this.celsius * 9 / 5 + 32;
  }
  set fahrenheit(value: number) {
    this.celsius = (value - 32) * 5 / 9;
  }
  get kelvin(): number {
    return this.celsius + 273.15;
  }
  warm(by: number): number {
    this.fahrenheit = this.fahrenheit + by;
    return this.celsius;
  }
}
function main(): number {
  const t = new Temperature();
  check(t.fahrenheit === 32 && t.reads === 1, 1);
  t.fahrenheit = 212;
  check(t.kelvin === 373.15 && t.reads === 1, 2);
  check(t.warm(18) === 110 && t.reads === 2, 3);
  t.fahrenheit += 18;
  check(t.fahrenheit === 248 && t.reads === 4, 4);
  return failed;
}
