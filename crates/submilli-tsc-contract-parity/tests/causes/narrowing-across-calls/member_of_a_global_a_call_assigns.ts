// result: undefined
// sites: 13
// A global narrowed to a `string`, then a call that assigns it a number, then
// a member of it.
// Row `narrowing-across-calls` of docs/divergences.md §7: the back end runs it otherwise.
let g: string | number = "a";
function set(): void {
  g = 5;
}
function main(): string {
  if (typeof g === "string") {
    set();
    return String(g.length);
  }
  return "no";
}
