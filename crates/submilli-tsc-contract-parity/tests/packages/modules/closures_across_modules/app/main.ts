// result: 0
import { addThenCount, applyTwice, madeCount, makeCounter } from "@test/closures";

function main(): number {
  const c = makeCounter(5);
  c();
  if (c() !== 10) return 1;
  if (applyTwice((n) => n * 3, 2) !== 18) return 2;
  if (addThenCount(4) !== 10) return 3;
  if (madeCount() !== 2) return 4;
  return 0;
}
