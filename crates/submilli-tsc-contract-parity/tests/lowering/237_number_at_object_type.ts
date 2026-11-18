// result: 0
// A number held at an object type its apparent type satisfies (D-234):
// its member read through `Number` by the value (INT-030). Until
// `00c48549` (SUB-2263, INT-041's re-pin) the back end gave a module that
// did not load, row `built-in-object-slot`.
function other(d: number): string {
  return "obj";
}
function fixed(x: { toFixed: (d: number) => string }): string {
  return x.toFixed(1);
}
function main(): number {
  if (fixed({ toFixed: other }) !== "obj") return 1;
  if (fixed(2.25) !== "2.3") return 2;
  return 0;
}
