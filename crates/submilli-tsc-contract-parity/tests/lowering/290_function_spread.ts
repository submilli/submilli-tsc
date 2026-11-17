// result: 0
// The spread of a value of a function type into an object literal
// (INT-032): TypeScript's spread type of a function names no field, and a
// function has no own enumerable field to copy.
function five(): number { return 5; }
function main(): number {
  const f: () => number = five;
  const o = { ...f, z: 1 };
  if (Object.keys(o).length !== 1 || o.z !== 1) return 1;
  return 0;
}
