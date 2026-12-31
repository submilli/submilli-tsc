// result: 8 true true true true 1 2 2 2 5 6 7 a a,b
import { count, double, identity, list, live, same, step, table, twice } from "@t/base";
import { f, id, n, t } from "@t/both";

function main(): string {
  const before = n;
  step();
  const first = t.join(",");
  list.push("b");
  const equal = [f === double, double === twice, table === t, identity === same];
  return `${f(4)} ${equal.join(" ")} ${before} ${count} ${live} ${n} ${id(5)} ${identity(6)} ${same(7)} ${first} ${table.join(",")}`;
}
