// result: undefined
// sites: 11, 13
// A local that a closure assigns between the test and the read (INT-021):
// the pin's flow walk does not follow the call.
// Row `narrowing-across-calls` of docs/divergences.md §7: the back end runs it otherwise.
function main(): string {
  let g: string | number = "a";
  const set = (): void => {
    g = 5;
  };
  if (typeof g === "string") {
    set();
    return String(g.length);
  }
  return "x";
}
