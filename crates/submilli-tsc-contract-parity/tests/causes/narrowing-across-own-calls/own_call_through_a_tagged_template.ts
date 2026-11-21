// result: undefined
// sites: 16
// The row's program with the closure calling itself through a tagged
// template (INT-045: the call of its tag): a `let` of the function around
// it outlives the call, which assigns it.
// Row `narrowing-across-own-calls` of docs/divergences.md §7: the back end runs it otherwise.
function main(): string {
  let g: string | number = "a";
  const f = (s: readonly string[], n: number): number => {
    if (n === 0) {
      g = 5;
      return 0;
    }
    if (typeof g === "string") {
      f`${0}`;
      return g.length;
    }
    return -1;
  };
  return String(f`${1}`);
}
