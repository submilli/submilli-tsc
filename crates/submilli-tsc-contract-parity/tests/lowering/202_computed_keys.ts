// result: 0
// Computed keys in an object literal (INT-019): the key runs before its
// value, in source order, and a string or number key names the property.
let order = 0;
function key(step: number, name: string): string {
  order = order * 10 + step;
  return name;
}
function value(step: number, v: number): number {
  order = order * 10 + step;
  return v;
}
function ordered(): number {
  return order;
}
function main(): number {
  const o: Record<string, number> = { [key(1, "a")]: value(2, 1), b: value(3, 2), [key(4, "c")]: 3 };
  if (o["a"] !== 1 || o["b"] !== 2 || o["c"] !== 3) return 1;
  if (ordered() !== 1234) return 2;
  const n: { [k: number]: string } = { [1 + 1]: "two" };
  if (n[2] !== "two") return 3;
  const literal = { ["k"]: 5 };
  if (literal.k !== 5) return 4;
  return 0;
}
