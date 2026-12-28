// result: 0
// A static member that reads `this` has a copy in each class below its own;
// the arguments of a call in it that leaves an optional parameter out read
// the running class's statics through `this` in each (INT-132 (b), D-1252):
// of a host class's static, in a closure too, and of a method, an optional
// one and a call signature, whose arguments the back end keeps as a list.
class Day extends Temporal.PlainDate {
  static text(day: string): string {
    return "2020-01-" + day;
  }
  static plain(): string {
    return String(this.from(this.text("01")));
  }
  static closure(day: string): string {
    const make = () => this.from(this.text(day));
    return String(make());
  }
  static above(day: string): string {
    return String(super.from(this.text(day)));
  }
  static optional(day: string): string {
    const make = () => this?.["from"]?.(this.text(day));
    return String(make());
  }
  static host(day: string): string {
    const make = () => Temporal.PlainDate.from(this.text(day));
    return String(make());
  }
}
class Later extends Day {
  static override text(day: string): string {
    return "2021-02-" + day;
  }
}

interface Join {
  join(a: string, b?: string): string;
}
interface Call {
  (a: string, b?: string): string;
}
class Joiner implements Join {
  join(a: string, b?: string): string {
    return a + String(b);
  }
}
class First {
  static key(): string {
    return "a";
  }
  static joined(join: Join | null): string {
    return join?.join(this.key()) ?? "none";
  }
  static called(of: { call: Call }): string {
    return of.call(this.key()) + of.call?.(this.key());
  }
}
class Second extends First {
  static override key(): string {
    return "b";
  }
}

function main(): number {
  if (Day.plain() + Later.plain() !== "2020-01-012021-02-01") return 1;
  if (Day.closure("02") + Later.closure("03") !== "2020-01-022021-02-03") return 2;
  if (Day.above("04") + Later.above("05") !== "2020-01-042021-02-05") return 3;
  if (Day.optional("06") + Later.optional("07") !== "2020-01-062021-02-07") return 4;
  if (Day.host("08") + Later.host("09") !== "2020-01-082021-02-09") return 5;
  const join: Join = new Joiner();
  if (Second.joined(join) !== "bundefined") return 6;
  const of = { call: (a: string, b?: string): string => a + String(b) };
  if (Second.called(of) !== "bundefinedbundefined") return 7;
  return 0;
}
