// result: 0
// A string key that is a number's canonical name (INT-019): the element
// it names, of an array, a tuple and a string, read and written.
function main(): number {
  const xs: number[] = [10, 20];
  if (xs["1"] !== 20) return 1;
  xs["0"] = 5;
  if (xs[0] !== 5) return 2;
  const t: [number, string] = [1, "s"];
  if (t["0"] !== 1 || t["1"] !== "s") return 3;
  if ("xyz"["2"] !== "z") return 4;
  return 0;
}
