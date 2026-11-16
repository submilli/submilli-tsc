// result: 0
// An element of an object type whose key is no literal (INT-019): a
// `const` of a literal type, a key of a union of the type's keys, and a
// call that gives a key, run once, read and written by the property's
// name.
type P = { x: number; y: number };
let calls = 0;
function key(): "y" {
  calls = calls + 1;
  return "y";
}
function counted(): number {
  return calls;
}
function main(): number {
  const p: P = { x: 1, y: 2 };
  const k = "x";
  if (p[k] !== 1) return 1;
  p[k] = 5;
  if (p.x !== 5) return 2;
  let which: "x" | "y" = "y";
  if (counted() > 0) which = "x";
  if (p[which] !== 2) return 3;
  if (p[key()] !== 2) return 4;
  p[key()] = 7;
  if (p.y !== 7 || counted() !== 2) return 5;
  return 0;
}
