import { Counted, twice, counter, step } from "@t/mid";
import { C, double, counter as own } from "@t/base";

export { Counted as Again, twice as again } from "@t/mid";

export class Sub extends Counted {
  get(): number {
    return super.get() + 100;
  }
}

export function check(): string {
  const c: C = new Counted(5);
  const u: unknown = c;
  const before = counter;
  step();
  return `${u instanceof C} ${u instanceof Sub} ${twice === double} ${before} ${counter} ${own} ${c.get()} ${Counted.label()}`;
}
