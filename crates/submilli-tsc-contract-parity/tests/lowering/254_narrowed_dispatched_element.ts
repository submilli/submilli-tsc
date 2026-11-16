// result: 0
// A narrowed element read decided by the value, by a number key and by a
// number's name, on a union and on an object type a string is a value of
// (INT-030, review round 10).
function f(x: string | { 0: string | null }): number {
  if (x[0] !== null) return x[0].length;
  return -1;
}
function g(x: string | { "1": string | null }): number {
  if (x["1"] !== null) return x["1"].length;
  return -1;
}
type W = { 0?: string; length: number };
function h(x: W): number {
  if (x[0] !== undefined) { return x[0].length; }
  return -1;
}
function main(): number {
  if (f("ab") !== 1 || f({ 0: "xyz" }) !== 3 || f({ 0: null }) !== -1) return 1;
  if (g("ab") !== 1 || g({ "1": "qq" }) !== 2 || g({ "1": null }) !== -1) return 2;
  if (h({ 0: "abc", length: 1 }) !== 3 || h({ length: 0 }) !== -1) return 3;
  return 0;
}
