// result: 1 a.C.m 3 a#C#static.m 30 1 4 | 3 4 a#C#static.m | v 50 6 7 7 9 x n1 5
import { read, s, bump, m, Generic, Level, identity, named, add } from "@t/paths";
import type { Named } from "@t/paths";

class Sub extends Generic<string> {}

function main(): string {
  const first = read();
  const before = s;
  bump();
  const n: Named = named("n");
  const id = identity;
  return [
    first,
    `${before} ${s} ${m()}`,
    `${new Sub("v").value} ${Generic.s} ${Generic.count()} ${Generic.count()} ${Level.High} ${identity(9)} ${id("x")} ${n.name} ${add(2)(3)}`,
  ].join(" | ");
}
