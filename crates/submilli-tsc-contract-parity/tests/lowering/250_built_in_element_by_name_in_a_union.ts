// result: 0
// An element of a union of a built-in array and an object by a literal
// key: the objects' group reads it by name, JavaScript's `x["0"]` (INT-030,
// review round 9). Until `00c48549` (INT-041's re-pin) the back end
// trapped where the value was the built-in (SUB-2341, row
// `union-built-in-field`).
function f(x: string[] | { 0: string }): string {
  return x[0];
}
function g(x: Uint8Array | { 0: number }): number {
  return x[0];
}
function main(): number {
  if (f({ 0: "b" }) !== "b") return 1;
  if (f(["a"]) !== "a") return 2;
  if (g(new Uint8Array(1)) !== 0) return 3;
  return 0;
}
