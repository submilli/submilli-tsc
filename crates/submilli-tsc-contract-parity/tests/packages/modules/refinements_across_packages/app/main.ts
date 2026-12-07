// result: 1 2 3 4 5
import { f, n, box } from "@test/refined";

function main(): string {
  const o = { a: 1, b: 2 };
  const r = f(o);
  const b = box({ a: 4, c: "x" });
  return `${r.a} ${r.b} ${n({ a: 3 })} ${b.v.a} ${f({ a: 5 }).a}`;
}
