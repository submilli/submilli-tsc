// result: 0
// The spread of an `Error` into an object literal (INT-032): JavaScript
// copies its own enumerable fields, and an error's `message` is its own
// but not enumerable, its `name` its prototype's, so none is copied. Until
// `a9c910fb` the back end copied both (row `error-spread`, SUB-2365, fixed
// there, INT-070). At the type `Error`, whose members TypeScript gives the
// copy, the spread is row `spread-built-in-instance`'s error (O-134,
// PRF-061); at `object` the copy has none.
function main(): number {
  const e: object = new Error("m");
  const o = { ...e };
  if (Object.keys(o).length !== 0) return 1;
  if (Object.keys(Object.assign({}, new Error("m"))).length !== 0) return 2;
  return 0;
}
