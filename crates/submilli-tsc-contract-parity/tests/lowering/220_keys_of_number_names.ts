// result: 0
// A key of a string literal type that names a number (INT-019): the key
// runs, then reads or writes the element that number names, of an array,
// a tuple and a string.
let reads = 0;
function key(): "1" {
  reads = reads + 1;
  return "1";
}
function counted(): number {
  return reads;
}
function main(): number {
  const xs: number[] = [10, 20];
  const k = "1";
  const second = xs[k];
  if (second !== 20) return 1;
  xs[key()] = 30;
  if (xs[1] !== 30 || counted() !== 1) return 2;
  const t: [number, string] = [1, "a"];
  const z = "0";
  if (t[z] !== 1) return 3;
  if ("abc"[k] !== "b") return 4;
  return 0;
}
