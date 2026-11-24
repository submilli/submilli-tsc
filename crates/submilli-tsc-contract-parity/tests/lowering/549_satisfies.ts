// result: 0
// `satisfies` (INT-023, the operator's O-67, row `satisfies`): its
// operand, of the operand's own type, which TypeScript checks against
// the `satisfies` type and converts nothing: a literal keeps its literal
// type, an object literal its own fields, a generic function its
// genericity (I-236).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type Point = { x: number; y?: number };
function load<T>(key: string): T | undefined {
  return key === "" ? undefined : undefined;
}
function id<T>(x: T): T {
  return x;
}
function main(): number {
  const p = { x: 1, y: 2 } satisfies Point;
  check(p.x + p.y === 3, 1);
  const k = "a" satisfies string;
  const kk: "a" = k;
  check(kk === "a", 2);
  const o = { f: load } satisfies { f: (k: string) => string | undefined };
  check(o.f<number>("s") === undefined, 3);
  const g = id satisfies (x: number) => number;
  check(g<string>("ab").length === 2, 4);
  const xs = [1, 2] satisfies readonly number[];
  xs.push(3);
  check(xs.length === 3, 5);
  const nested = ({ v: 4 } satisfies { v: number }).v satisfies number;
  check(nested === 4, 6);
  return failed;
}
