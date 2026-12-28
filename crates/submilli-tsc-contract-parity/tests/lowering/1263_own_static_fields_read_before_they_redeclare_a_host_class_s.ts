// result: 0
// A class's own static field over a static it inherits from a host class
// (INT-132 (b)): until the field's initializer has run, JavaScript reads the
// host class's, through the `this` of a static member of a class above, by
// the class's name and through a class below; from then on, the field.
const seen: string[] = [];

class Base extends RegExp {
  static called(): string {
    return this.escape(".");
  }
  static value(): string {
    const escape = this.escape;
    return escape(".");
  }
}
class Own extends Base {
  static {
    seen.push(this.called(), this.value(), super.escape("."));
  }
  static override escape = (s: string): string => "o" + s;
  static {
    seen.push(this.called(), this.value());
  }
}
class Again extends Own {
  static {
    seen.push(this.called());
  }
  static override escape = (s: string): string => "a" + s;
}
class Below extends Own {
  static {
    seen.push(this.called());
  }
}

class Day extends Temporal.PlainDate {
  static text(): string {
    return this.from("2020-01-01").toString();
  }
}
class Fixed extends Day {
  static before = this.text();
  static override from: typeof Temporal.PlainDate.from = () =>
    new Temporal.PlainDate(1999, 1, 1);
  static after = this.text();
}
class Kept extends Day {
  static before = this.text();
  static override from: typeof Temporal.PlainDate.from = super.from;
}
class Named extends Temporal.PlainDate {
  static before = (() => Named.compare("2020-01-02", "2020-01-02"))();
  static override compare = (_a: unknown, _b: unknown): number => 7;
}

function main(): number {
  if (seen.join() !== "\\.,\\.,\\.,o.,o.,o.,o.") return 1;
  if (Own.called() + Again.called() + Below.value() !== "o.a.o.") return 2;
  if (Base.called() !== "\\.") return 3;
  if (Fixed.before !== "2020-01-01" || Fixed.after !== "1999-01-01") return 4;
  if (Kept.before !== "2020-01-01" || Kept.text() !== "2020-01-01") return 5;
  if (Named.before !== 0 || Named.compare(1, 2) !== 7) return 6;
  return 0;
}
