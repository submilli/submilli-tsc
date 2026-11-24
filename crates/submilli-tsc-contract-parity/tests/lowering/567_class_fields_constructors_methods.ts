// result: 0
// A script's class (INT-024, D-414): instance fields with and without
// initializers, `readonly`, a constructor that assigns them through
// `this`, methods that read and write fields and call other methods, and
// `new`; the field initializers run before the constructor's body, in
// the order of the source.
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
function note(text: string, value: number): number {
  order = order + text;
  return value;
}
class Counter {
  count: number;
  readonly step: number = note("step,", 2);
  label: string = "c";
  total = note("total,", 0);
  constructor(start: number) {
    order = order + "body,";
    this.count = start;
  }
  increment(): number {
    this.count = this.count + this.step;
    this.total += 1;
    return this.count;
  }
  twice(): number {
    this.increment();
    return this.increment();
  }
  describe(prefix: string): string {
    return `${prefix}${this.label}=${this.count}`;
  }
}
function main(): number {
  const c = new Counter(1);
  check(order === "step,total,body,", 1);
  check(c.count === 1 && c.step === 2 && c.label === "c" && c.total === 0, 2);
  check(c.increment() === 3 && c.count === 3, 3);
  check(c.twice() === 7 && c.total === 3, 4);
  c.label = "d";
  check(c.describe(">") === ">d=7", 5);
  c.count -= 2;
  c.count++;
  check(c.count === 6, 6);
  const d = new Counter(10);
  check(d.count === 10 && c.count === 6, 7);
  const counters: Counter[] = [c, d];
  let sum = 0;
  for (const each of counters) {
    sum += each.increment();
  }
  check(sum === 8 + 12, 8);
  return failed;
}
