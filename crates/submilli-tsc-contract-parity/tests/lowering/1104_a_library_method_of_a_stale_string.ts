// result: TypeError
// `b.v.toUpperCase()` past a call that stores a function where TypeScript
// narrowed `b.v` to a string: JavaScript throws a `TypeError`, as a function
// has no such method (row `stale-library-values`, PRF-034). The back end
// calls the string's method on it.
interface Box {
  v: string | (() => number);
}
function change(b: Box): void {
  b.v = () => 1;
}
function main(): string {
  const b: Box = { v: "a" };
  if (typeof b.v === "string") {
    change(b);
    try {
      return b.v.toUpperCase();
    } catch (error) {
      return error instanceof TypeError ? "TypeError" : "another";
    }
  }
  return "no";
}
