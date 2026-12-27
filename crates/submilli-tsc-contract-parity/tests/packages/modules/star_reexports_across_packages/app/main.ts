// result: 3 3 true 5 4 1 true own
import { C, Both, E, f, "f-g" as g, own, make, Value } from "@t/top";
import type { Only } from "@t/top";

function main(): string {
  const c: C = new Value();
  const only: Only = make();
  const both: Both = Both;
  const u: unknown = only;
  return `${c.get()} ${only.get()} ${u instanceof C} ${both.x} ${E.P} ${f()} ${f === g} ${own}`;
}
