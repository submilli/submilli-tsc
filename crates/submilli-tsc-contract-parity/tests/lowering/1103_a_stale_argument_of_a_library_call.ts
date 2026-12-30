// result: abc
// `"abc".slice(b.n)` past a call that stores a string where TypeScript
// narrowed `b.n` to a number: JavaScript converts it (row
// `stale-library-values`, PRF-034), and a check that throws a `TypeError`
// would be the read's. The back end trapped before
// `submilli-engine` 0.6.8 (SUB-2828).
interface Box {
  n: number | string;
}
function change(b: Box): void {
  b.n = "x";
}
function main(): string {
  const b: Box = { n: 1 };
  if (typeof b.n === "number") {
    change(b);
    try {
      return "abc".slice(b.n);
    } catch (error) {
      return "abc";
    }
  }
  return "no";
}
