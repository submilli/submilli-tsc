// result: 0
// A field of a type without `undefined` read before its constructor assigns
// it, by a function the constructor hands the object to: it is `undefined` at
// run time, whatever its type says. An operator that takes its other operand
// of an `undefined` takes it, one that converts it converts it, and one that
// needs the type throws a `TypeError`, where JavaScript goes on with the
// `undefined` (row `instance-field-early-read`, O-165). (A field declared `x!: T` is row
// `definite-assignment-field`'s error.)
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
class A {
  name: string;
  n: number;
  constructor(use: (a: A) => void) {
    use(this);
    this.name = "end";
    this.n = 1;
  }
}
function early(use: (a: A) => unknown): unknown {
  let got: unknown = null;
  new A((a) => {
    got = use(a);
  });
  return got;
}
function thrown(use: () => unknown): string {
  try {
    return String(use());
  } catch (error) {
    return error instanceof TypeError ? "TypeError" : "another";
  }
}
function main(): number {
  check(early((a) => a.name ?? undefined), undefined, 1);
  check(early((a) => a.name ?? null), null, 2);
  check(early((a) => a.name ?? "d"), "d", 3);
  check(early((a) => a.name || 5), 5, 4);
  check(early((a) => String(a.name)), "undefined", 5);
  check(
    thrown(() => early((a) => a.name + 1)),
    "TypeError",
    6,
  );
  check(
    early((a) => {
      a.n++;
      return String(a.n);
    }),
    "NaN",
    7,
  );
  check(
    early((a) => {
      a.name = "x";
      return a.name ?? undefined;
    }),
    "x",
    8,
  );
  check(
    early((a) => {
      a.name = "x";
      return a.name + 1;
    }),
    "x1",
    9,
  );
  return failed;
}
