// result: 0
// `b.s.x` past a call that replaces `b.s`, which TypeScript reads by the
// member it narrows `b.s` to: the operand of `??` it rules out is kept, as
// for a narrowed read itself, through `!`, `as` and `satisfies` as well
// (PRF-034, row `path-narrowing-across-calls`).
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
type Part = { kind: "n"; x: number } | { kind: "z"; x: null };
interface Box {
  s: Part;
  v: number | null;
}
function clear(b: Box): void {
  b.s = { kind: "z", x: null };
  b.v = null;
}
function main(): number {
  const b: Box = { s: { kind: "n", x: 1 }, v: 2 };
  if (b.s.kind === "n" && b.v !== null) {
    check(b.s.x ?? 5, 1, 1);
    clear(b);
    check(b.s.x ?? 5, 5, 2);
    check((b.s.x) ?? 5, 5, 3);
    check((b.v as number) ?? 5, 5, 4);
    check((b.v satisfies number) ?? 5, 5, 5);
  }
  return failed;
}
