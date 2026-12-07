// result: 3 6 4 c x! 10 15 31 3
import { Counter } from "@test/counter";
import { bump, rename } from "@test/uses";

function main(): string {
  const bumped = bump();
  const doubled = Counter.doubled;
  Counter.count = Counter.count + 1;
  const before = Counter.label;
  const first = `${bumped} ${doubled} ${Counter.count} ${before} ${rename("x")}!`;
  // Writes whose value is used, and writes by a pattern and a loop head.
  const assigned = (Counter.count = 10);
  const compound = (Counter.count += 5);
  [Counter.count] = [20];
  ({ v: Counter.count } = { v: 21 });
  for (Counter.count of [30, 31]) {}
  return `${first} ${assigned} ${compound} ${Counter.count} ${Counter.f + Counter["f#<get>"]()}`;
}
