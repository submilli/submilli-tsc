// result: 0
// A field declared `x!: T` and read before anything assigns it is `undefined`
// at run time, whatever its type says (row `definite-assignment-field`): an
// operator that takes its other operand of an `undefined` takes it, one that
// converts it converts it, and one that needs the type throws a `TypeError`.
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
class A {
  name!: string;
  n!: number;
  joined(): string {
    return `${this.name}${this.n}`;
  }
}
function thrown(use: () => unknown): string {
  try {
    return String(use());
  } catch (error) {
    return error instanceof TypeError ? "TypeError" : "another";
  }
}
function main(): number {
  check(new A().name ?? undefined, undefined, 1);
  check(new A().name ?? null, null, 2);
  check(new A().name ?? "d", "d", 3);
  check(new A().name || 5, 5, 4);
  check(new A().joined(), "undefinedundefined", 5);
  check(
    thrown(() => new A().name + 1),
    "TypeError",
    6,
  );
  const a = new A();
  a.n++;
  check(String(a.n), "NaN", 7);
  a.name = "x";
  check(a.name ?? undefined, "x", 8);
  check(a.name + 1, "x1", 9);
  return failed;
}
