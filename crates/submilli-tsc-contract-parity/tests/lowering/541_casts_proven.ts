// result: 0
// Casts TypeScript's assignability proves (INT-023, D-399): the operand's
// type is assignable to the cast's, so the cast is the contract's `Cast`
// with no check (upstream's proven upcast), or the operand itself where
// the two types are one. `as const` and `satisfies` change no value.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type Point = { x: number; y: number };
interface Named { name: string }
function main(): number {
  const n = 1 as number;
  check(n === 1, 1);
  const wide = "ab" as string | number;
  check(typeof wide === "string" && wide.length === 2, 2);
  const point = { x: 1, y: 2, z: 3 } as Point;
  check(point.x + point.y === 3, 3);
  const xs = [1, 2, 3] as readonly number[];
  check(xs.length === 3 && xs[2] === 3, 4);
  const named = { name: "n", extra: true } as Named;
  check(named.name === "n", 5);
  const u = 5 as unknown;
  check(typeof u === "number", 6);
  const same = "s" as string;
  check(same === "s", 7);
  const tuple = [1, "a"] as const;
  check(tuple[0] === 1 && tuple[1] === "a", 8);
  const frozen = { a: 1, b: [2, 3] } as const;
  check(frozen.a + frozen.b[1] === 4, 9);
  const literal = "k" as const;
  check(literal.length === 1, 10);
  const opt = null as Point | null;
  check(opt === null, 11);
  const nested = (1 as unknown) as number;
  check(nested === 1, 12);
  const angle = <number>7;
  check(angle === 7, 13);
  const pt = { x: 3, y: 4 } satisfies Point;
  check(pt.x * pt.y === 12, 14);
  const k = "lit" satisfies string;
  check(k === "lit", 15);
  const list = [1, 2] satisfies number[];
  check(list.length === 2, 16);
  return failed;
}
