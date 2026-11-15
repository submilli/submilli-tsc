// A function that tests, reads and assigns a top-level `let` and calls a
// function value it is given: the script passes no value of this function
// anywhere, so the call cannot run it.
let g: string | number = "a";
function h(): number {
  return 1;
}
function f(k: () => number): number {
  if (typeof g === "string") {
    k();
    return g.length;
  }
  g = 5;
  return -1;
}
function main(): string {
  return String(f(h));
}
