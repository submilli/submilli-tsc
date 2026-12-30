// result: 0
// `super(…)` whose value is discarded (INT-068, row `super-call-value`,
// O-152: any other use is rejected): a statement, in parentheses, the
// operand of `void`, a comma's left operand, the right operand of a
// comma that is a statement, and under a cast or a `satisfies` (a `for`
// loop's head is `1448`'s, SUB-2489; a `!` reads the value, O-42).
// Each runs the base's constructor once, in the statement's order.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let order = "";
function note(s: string): number {
  order = order + s;
  return order.length;
}
class Base {
  v: number;
  constructor(v: number) {
    this.v = v;
    note("b");
  }
}
class InParens extends Base {
  constructor() {
    (super(1));
    note("p");
  }
}
class InVoid extends Base {
  constructor() {
    void super(2);
    note("v");
  }
}
class CommaLeft extends Base {
  constructor() {
    super(3), note("l");
  }
}
class CommaRight extends Base {
  constructor() {
    note("r"), super(4);
  }
}
class UnderCast extends Base {
  constructor() {
    super(5) as unknown;
    note("a");
  }
}
class UnderSatisfies extends Base {
  constructor() {
    super(7) satisfies unknown;
    note("s");
  }
}
function main(): number {
  order = "";
  check(new InParens().v === 1, 1);
  check(order === "bp", 2);
  order = "";
  check(new InVoid().v === 2, 3);
  check(order === "bv", 4);
  order = "";
  check(new CommaLeft().v === 3, 5);
  check(order === "bl", 6);
  order = "";
  check(new CommaRight().v === 4, 7);
  check(order === "rb", 8);
  order = "";
  check(new UnderCast().v === 5, 9);
  check(new UnderSatisfies().v === 7, 11);
  check(order === "babs", 12);
  return failed;
}
