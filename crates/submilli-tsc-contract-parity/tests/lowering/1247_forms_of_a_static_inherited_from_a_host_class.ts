// result: 0
// The forms a static inherited from a built-in's constructor is reached by
// (INT-132 (b), I-628): `this` and `super` in a static method, block and
// field, a key, a key of several names, an optional call, a value.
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
  static first: number = this.from("2020-01-02").year;
  static second = 0;
  static {
    Day.second = this.from("2021-01-02").year + super.from("2020-01-02").month;
  }
  static viaThis(text: string): Temporal.PlainDate {
    return this.from(text);
  }
  static viaSuper(text: string): Temporal.PlainDate {
    return super.from(text);
  }
  static viaArrow(text: string): Temporal.PlainDate {
    const make = (): Temporal.PlainDate => this["from"](text);
    return make();
  }
  static viaSuperKey(text: string): Temporal.PlainDate {
    return super["from"](text);
  }
  static viaKey(key: "from" | "fromJson"): Temporal.PlainDate {
    return this[key]("2020-01-02");
  }
  static same(): boolean {
    return this.from === Temporal.PlainDate.from && super.from === this.from;
  }
  static get today(): number {
    return this.compare("2020-01-02", "2020-01-01");
  }
  next(): Temporal.PlainDate {
    return Day.from(this.add({ days: 1 }));
  }
}
class R extends RegExp {
  static quoted(text: string): RegExp {
    return new RegExp(this.escape(text) + super.escape(text));
  }
}
const from = "from";
function chosen(key: "from" | "fromJson"): Temporal.PlainDate {
  return Day[key]("2020-01-02");
}
function apply(make: (text: string) => Temporal.PlainDate): number {
  return make("2020-01-02").year;
}
function main(): number {
  check(Day.first === 2020 && Day.second === 2022, 1);
  check(Day.viaThis("2020-01-02").year === 2020, 2);
  check(Day.viaSuper("2020-01-02").year === 2020, 3);
  check(Day.viaArrow("2020-01-02").year === 2020, 4);
  check(Day.viaSuperKey("2020-01-02").year === 2020, 5);
  check(Day.viaKey("from").year + Day.viaKey("fromJson").year === 4040, 6);
  check(Day.same(), 7);
  check(Day.today === 1, 8);
  check(new Day(2020, 1, 2).next().day === 3, 9);
  check(R.quoted(".").test("..") && !R.quoted(".").test("ab"), 10);
  check(Day["from"]("2020-01-02").year === 2020, 11);
  check(Day[from]("2020-01-02").year === 2020, 12);
  check((Day).from("2020-01-02").year === 2020, 13);
  check(Day!.from("2020-01-02").year === 2020, 14);
  check(Day?.from("2020-01-02").year === 2020, 15);
  check(Day.from?.("2020-01-02").year === 2020, 16);
  check(chosen("from").year + chosen("fromJson").year === 4040, 17);
  check(apply((text) => Day.from(text)) === 2020, 18);
  const make = Day.from;
  check(make("2020-01-02").year === 2020, 19);
  check(make === Temporal.PlainDate.from && Day["from"] === make, 20);
  check(typeof Day.from === "function", 21);
  check(["2020-01-02"].map((text) => Day.from(text).day).join() === "2", 22);
  return failed;
}
