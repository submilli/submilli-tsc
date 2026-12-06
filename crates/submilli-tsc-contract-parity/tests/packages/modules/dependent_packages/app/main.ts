// result: 0
// console: <c>
// console: <<c>>
import { Counter, twice } from "@test/base";
import { counter, nameOf, quadruple } from "@test/mid";

function main(): number {
  if (quadruple(3) !== 12) return 1;
  if (twice(4) !== 8) return 2;
  const c = counter("c");
  console.log(c.name);
  console.log(nameOf(c));
  c.bump();
  if (c.bump() !== 2) return 3;
  if (!(c instanceof Counter)) return 4;
  return 0;
}
