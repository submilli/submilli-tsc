// result: 0
// The spread of an `Error` into an object literal (INT-032): JavaScript
// copies its own enumerable fields, and an error's `message` is its own
// but not enumerable, its `name` its prototype's, so none is copied
// (TypeScript's spread type names both: row `spread-built-in-instance`,
// Proposed). Until `a9c910fb` the back end copied both (row
// `error-spread`, SUB-2365, fixed there, INT-070).
function main(): number {
  const o = { ...new Error("m") };
  if (Object.keys(o).length !== 0) return 1;
  return 0;
}
