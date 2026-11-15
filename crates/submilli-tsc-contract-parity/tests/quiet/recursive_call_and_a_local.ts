// A recursive function that tests, assigns and reads a local of its own:
// each call has its own local (`narrowing-across-own-calls` is about a
// `let` of the script's top level).
function f(n: number): number {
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
}
function main(): string {
  return String(f(1));
}
