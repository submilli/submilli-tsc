// A local that a closure assigns between the test and the read (INT-021):
// the pin's flow walk does not follow the call.
// Row `narrowing-across-calls` (PRF-005): in `submilli` mode the read holds no
// narrowing, an error of the pin's; JavaScript gives undefined.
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
