// result: 8 1 2 base 2 3 6
import { C, double, counter, step } from "@t/mid";

function main(): string {
  const before = counter;
  step();
  const first = new C(3);
  const second = new C(double(first.get()));
  return `${double(4)} ${before} ${counter} ${C.label()} ${C.made} ${first.get()} ${second.get()}`;
}
