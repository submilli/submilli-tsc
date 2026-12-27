// result: true false true 1 2 2 5 base | true true true true 3 3 7 107 4 base
import { C, double, counter } from "@t/base";
import { Counted, twice, counter as through, step } from "@t/mid";
import { Again, again, Sub, check } from "@t/top";

function read(c: C): number {
  return c.get();
}

function main(): string {
  const checked = check();
  step();
  const c = new Again(7);
  const u: unknown = c;
  const s: unknown = new Sub(7);
  const same = [u instanceof C, s instanceof Counted, twice === double, again === double];
  return `${checked} | ${same.join(" ")} ${counter} ${through} ${read(c)} ${read(new Sub(7))} ${C.made} ${Sub.label()}`;
}
