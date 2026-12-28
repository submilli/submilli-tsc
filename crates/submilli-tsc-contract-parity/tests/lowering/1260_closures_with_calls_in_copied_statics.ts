// result: 0
// A static member that reads `this` has a copy in each class below its own;
// a closure in it whose call leaves an optional argument out captures the
// member's parameter in each of them (INT-132 (b)): through a static the
// class inherits from a host class (`super.from(s)`, `this.from(s)`), and
// through the host class itself in a class of the script's own.

class Day extends Temporal.PlainDate {
  static named(s: string): number {
    const make = () => super.from(s);
    return make().day;
  }
  static own(s: string): number {
    return ((f) => f(s))(this.from).month;
  }
}
class Later extends Day {}
class Last extends Later {}

class Plain {
  static one(): number {
    return 1;
  }
  static year(s: string): number {
    const make = () => Temporal.PlainDate.from(s);
    return make().year + this.one();
  }
}
class Below extends Plain {
  static override one(): number {
    return 2;
  }
}

function main(): number {
  if (Day.named("2020-01-02") !== 2) return 1;
  if (Later.named("2020-01-03") !== 3) return 2;
  if (Last.named("2020-01-04") !== 4) return 3;
  if (Day.own("2020-05-02") !== 5) return 4;
  if (Last.own("2020-06-02") !== 6) return 5;
  if (Plain.year("2020-01-02") !== 2021) return 6;
  if (Below.year("2021-01-02") !== 2023) return 7;
  return 0;
}
