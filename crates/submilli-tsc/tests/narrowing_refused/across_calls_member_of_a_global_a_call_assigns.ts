// A global narrowed to a `string`, then a call that assigns it a number, then
// a member of it.
// Row `narrowing-across-calls` (PRF-005): in `submilli` mode the read holds no
// narrowing, an error of the pin's; JavaScript gives undefined.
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
