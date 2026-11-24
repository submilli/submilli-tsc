// result: 0
// A class's static fields written as globals (INT-024, D-414): `=`, a
// compound assignment, prefix and postfix updates, as statements and as
// values; a static method with a defaulted parameter.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Counter {
  static instances: number = 0;
  static readonly label: string = "ctr";
  static create(start: number = 5): Counter { Counter.instances++; return new Counter(start); }
  constructor(public n: number) {}
  static describe(c: Counter): string { return Counter.label + ":" + c.n; }
}
function main(): number {
  const c = Counter.create();
  const d = Counter.create(2);
  check(Counter.instances === 2 && c.n === 5 && d.n === 2, 1);
  check(Counter.describe(d) === "ctr:2", 2);
  Counter.instances = Counter.instances * 10;
  check(Counter.instances === 20, 3);
  const before = Counter.instances--;
  check(before === 20 && Counter.instances === 19, 4);
  check(++Counter.instances === 20, 5);
  check((Counter.instances += 5) === 25, 6);
  return failed;
}
