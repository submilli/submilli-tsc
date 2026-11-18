// A closure that tests, assigns and reads a local of its own and calls
// itself: each call has its own local (`narrowing-across-own-calls` is
// about a `let` that outlives the reading function's call).
function main(): string {
  const f = (n: number): number => {
    let v: string | number = "ab";
    if (n === 0) {
      v = 5;
      return 0;
    }
    if (typeof v === "string") {
      f(0);
      return v.length;
    }
    return -1;
  };
  return String(f(1));
}
