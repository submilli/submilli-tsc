// result: undefined
// sites: 15
// The row's program in a closure (INT-021): a `let` of the function
// around it outlives the closure's call, which assigns it.
// Row `narrowing-across-own-calls` of docs/divergences.md §7: the back end runs it otherwise.
function main(): string {
  let g: string | number = "a";
  const f = (n: number): number => {
    if (n === 0) {
      g = 5;
      return 0;
    }
    if (typeof g === "string") {
      f(0);
      return g.length;
    }
    return -1;
  };
  return String(f(1));
}
