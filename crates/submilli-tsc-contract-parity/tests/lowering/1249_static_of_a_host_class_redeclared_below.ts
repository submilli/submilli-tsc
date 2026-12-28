// result: 0
// A class below redeclares a static its base inherits from a built-in's
// constructor (INT-132 (b)): the `this` of a static method run on it reaches
// its own, `super` and the base's name the built-in's.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Day extends Temporal.PlainDate {
  static byThis(text: string): number {
    return this.from(text).year;
  }
  static byKey(text: string): number {
    return this["from"](text).year;
  }
  static byValue(text: string): number {
    const make = this.from;
    return make(text).year;
  }
  static bySuper(text: string): number {
    return super.from(text).year;
  }
  static byName(text: string): number {
    return Day.from(text).year;
  }
}
type Item = Parameters<typeof Temporal.PlainDate.from>[0];
type Options = Parameters<typeof Temporal.PlainDate.from>[1];
class Fixed extends Day {
  static override from(item: Item, options?: Options): Temporal.PlainDate {
    return new Temporal.PlainDate(1999, 1, 1);
  }
  static above(text: string): number {
    return super.from(text).year;
  }
}
class Below extends Fixed {}
class Beside extends Day {}
const text = "2020-01-02";
function main(): number {
  check(Day.byThis(text) === 2020 && Beside.byThis(text) === 2020, 1);
  check(Fixed.byThis(text) === 1999 && Below.byThis(text) === 1999, 2);
  check(Day.byKey(text) === 2020 && Fixed.byKey(text) === 1999, 3);
  check(Day.byValue(text) === 2020 && Below.byValue(text) === 1999, 4);
  check(Fixed.bySuper(text) === 2020 && Below.bySuper(text) === 2020, 5);
  check(Fixed.byName(text) === 2020 && Below.byName(text) === 2020, 6);
  check(Fixed.from(text).year === 1999 && Below.from(text).year === 1999, 7);
  check(Beside.from(text).year === 2020 && Fixed.above(text) === 2020, 8);
  return failed;
}
