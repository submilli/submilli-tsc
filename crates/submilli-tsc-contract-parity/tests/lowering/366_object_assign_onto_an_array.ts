// result: 0
// `Object.assign` of a named property onto an array (found by INT-036's
// review, its fifth fix checks, probing the premise of row
// `flat-static-type`): JavaScript adds the array's own property and
// returns the array. The engine's rules reject the call since
// `e319ffe7`, where the back end threw at it (SUB-2391, row `built-in-expando-property`; the ledger holds this
// script to that failure).
function main(): number {
  const a: number[] = [1, 2];
  // (The prelude's `Object.assign` gives its target's type, I-043; `in`
  // narrows to the property.)
  Object.assign(a, { extra: 3 });
  if (!("extra" in a)) return 1;
  if (a.extra !== 3) return 2;
  if (a.length !== 2 || a[0] !== 1) return 3;
  return 0;
}
