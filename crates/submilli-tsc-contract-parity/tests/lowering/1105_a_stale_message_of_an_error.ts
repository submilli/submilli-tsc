// result: 5
// `new Error(b.v)` past a call that stores a number where TypeScript narrowed
// `b.v` to a string: JavaScript's message is the number's text (row
// `stale-library-values`, PRF-034). The back end trapped before
// `submilli-engine` 0.6.8 (SUB-2828).
interface Box {
  v: string | number;
}
function change(b: Box): void {
  b.v = 5;
}
function main(): string {
  const b: Box = { v: "a" };
  if (typeof b.v === "string") {
    change(b);
    try {
      return new Error(b.v).message;
    } catch (error) {
      return "5";
    }
  }
  return "no";
}
