// result: 0
// Tuples (INT-019): a spread of a tuple into a tuple literal, an optional
// element left out, an element at a key that is no literal, and an empty
// array literal of an annotated type.
function main(): number {
  const t: [number, string] = [1, "a"];
  const u: [number, string, boolean] = [...t, true];
  if (u[2] !== true || u[0] !== 1) return 1;
  const o: [number, string?] = [1];
  if (o.length !== 1) return 2;
  let i = 1;
  // (PRF-021, D-935) generic-limits: the tuple is read by a key that is no
  // literal through the array type it is held at.
  const xs: (number | string)[] = t;
  const v = xs[i];
  if (v !== "a") return 3;
  const e: string[] = [];
  e.push("x");
  if (e.length !== 1) return 4;
  return 0;
}
