// result: 0
// A write whose target is a non-null assertion (INT-023, I-195): it
// writes what it asserts (`o.p! = 3` writes `o.p`), and a compound
// write, a logical one or an update reads the target through the
// assertion, which the run time checks (O-42). Names, properties and
// elements; as statements and as values; in assignment patterns and in a
// `for…of`'s head; and through `satisfies`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type O = { p?: number; q?: string; xs?: number[] };
enum Level {
  Low = 1,
  High = 2,
}
function main(): number {
  const o: O = { p: 1, q: "a", xs: [1, 2] };
  o.p! += 1;
  check(o.p === 2, 1);
  o.p! = o.p! * 3;
  check(o.p === 6, 2);
  o.q! += "b";
  check(o.q === "ab", 3);
  o.p!++;
  ++o.p!;
  check(o.p === 8, 4);
  o.xs![0]! = 5;
  o.xs![1]! += 10;
  check(o.xs![0] === 5 && o.xs![1] === 12, 5);
  const v = (o.p! += 2);
  check(v === 10, 6);
  const w = o.p!--;
  check(w === 10 && o.p === 9, 7);
  let x: number | undefined = 4;
  x! += 1;
  x!++;
  ++x!;
  check(x === 7, 8);
  const y = x!++;
  check(y === 7 && x === 8, 9);
  (x!)! *= 2;
  check(x === 16, 10);
  let a: number | undefined;
  let b: number | undefined;
  [a!, b!] = [1, 2];
  check(a === 1 && b === 2, 11);
  const target: O = {};
  ({ p: target.p! } = { p: 3 });
  check(target.p === 3, 12);
  let sum = 0;
  for (a! of [10, 20]) {
    sum += a;
  }
  check(sum === 30 && a === 20, 13);
  const head: O = {};
  for (head.p! of [7, 8]) {
    sum += head.p!;
  }
  check(sum === 45 && head.p === 8, 14);
  const t: O = { q: "" };
  t.q! ||= "z";
  check(t.q === "z", 15);
  // Through `satisfies`, which writes its operand (round 2 of INT-023's
  // review): TypeScript checks the value against the operand's type.
  let c: string | number = "s";
  (c satisfies string | number) = "tt";
  check(c.length === 2, 16);
  let n = 1;
  (n satisfies number) += 2;
  check(n === 3, 17);
  const box = { p: 0 };
  (box.p satisfies number) = 19;
  [(box.p satisfies number)] = [20];
  check(box.p === 20, 18);
  // A name's write through `!` of an enum (round 3); an update `e!++`
  // is row `nominal-enums`'s (O-31, STC0069), so its repair, the cast.
  let e: Level | undefined = Level.Low;
  const before = e!;
  e! = (e! + 1) as Level;
  check(before === Level.Low && e === Level.High, 19);
  return failed;
}
