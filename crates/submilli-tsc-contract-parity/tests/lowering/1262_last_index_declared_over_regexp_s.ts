// result: 0
// `lastIndex` is a data property the `RegExp` constructor defines on each
// instance, not configurable (ECMA-262's RegExpAlloc), so a subclass's own
// field or parameter property of the name, which defines the instance's
// property again as an enumerable one, throws (INT-132, D-1251, SUB-2650).
class Field extends RegExp {
  lastIndex = 3;
}
class Parameter extends RegExp {
  constructor(public override lastIndex: number) {
    super("a");
  }
}
class Written extends RegExp {
  constructor() {
    super("a", "g");
    this.lastIndex = 3;
  }
}

let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function throws(make: () => unknown): boolean {
  try {
    make();
    return false;
  } catch (error) {
    return error instanceof TypeError;
  }
}

function main(): number {
  check(throws(() => new Field("a")), 1);
  check(throws(() => new Parameter(3)), 2);
  check(new Written().lastIndex === 3, 3);
  return failed;
}
