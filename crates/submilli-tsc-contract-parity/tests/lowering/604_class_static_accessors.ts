// result: 0
// Static accessors (INT-066): a static getter and setter pair read,
// written, updated and written through patterns and a loop; a getter
// alone; a setter alone; one read through a subclass that inherits it,
// and through the `this` of a subclass's static field initializer and
// static block; one beside a static of the name its getter's function
// would take; each accessor's body run where JavaScript runs it, once
// per use.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let log = "";
class Temp {
  static celsius: number = 20;
  static get fahrenheit(): number {
    log += "g";
    return (Temp.celsius * 9) / 5 + 32;
  }
  static set fahrenheit(f: number) {
    log += "s";
    Temp.celsius = ((f - 32) * 5) / 9;
  }
  static get label(): string {
    return "T" + Temp.celsius;
  }
}
class Counter {
  static count: number = 0;
  static set bump(n: number) {
    Counter.count += n;
  }
}
class Kelvin extends Temp {
  static get kelvin(): number {
    return Temp.celsius + 273;
  }
  static start: number = this.fahrenheit;
  static {
    this.fahrenheit = 50;
  }
}
class Named {
  static get x(): number {
    return 1;
  }
  static "x#<get>"(): number {
    return 2;
  }
}
function main(): number {
  check(Kelvin.start === 68 && Temp.celsius === 10 && log === "gs", 17);
  Temp.fahrenheit = 68;
  log = "";
  check(Named.x + Named["x#<get>"]() === 3, 18);
  check(Temp.fahrenheit === 68 && log === "g", 1);
  Temp.fahrenheit = 212;
  check(Temp.celsius === 100 && log === "gs", 2);
  Temp.fahrenheit += 18;
  check(Temp.celsius === 110 && log === "gsgs", 3);
  const v = (Temp.fahrenheit = 32);
  check(v === 32 && Temp.celsius === 0, 4);
  log = "";
  const old = Temp.fahrenheit++;
  check(old === 32 && Temp.fahrenheit === 33 && log === "gsg", 5);
  check(Temp["fahrenheit"] === 33 && Temp.label === "T" + Temp.celsius, 6);
  Counter.bump = 3;
  Counter.bump = 4;
  check(Counter.count === 7, 7);
  check(Kelvin.fahrenheit === 33 && Kelvin.kelvin === Temp.celsius + 273, 8);
  [Temp.fahrenheit] = [50];
  check(Temp.celsius === 10, 9);
  ({ x: Temp.fahrenheit } = { x: 68 });
  check(Temp.celsius === 20, 10);
  for (Temp.fahrenheit of [32, 41]) {
    log += "|";
  }
  check(Temp.celsius === 5, 11);
  const n = ++Temp.fahrenheit;
  check(n === 42 && Math.abs(Temp.celsius - 50 / 9) < 1e-9, 12);
  Temp.fahrenheit = 32;
  Temp.fahrenheit ||= 5;
  check(Temp.celsius === 0, 13);
  Temp.fahrenheit &&= 50;
  check(Temp.celsius === 10, 14);
  Kelvin.fahrenheit = 212;
  check(Temp.celsius === 100, 15);
  check(typeof Temp.fahrenheit === "number" && `${Temp.label}` === "T100", 16);
  check(Temp?.["fahrenheit"] === 212 && Kelvin?.["fahrenheit"] === 212, 19);
  return failed;
}
