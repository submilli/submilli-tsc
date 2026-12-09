// result: 0
// INT-142's review, round 1 (D-195): a checked cast to `{ global: true }`
// tests the field's literal: a `RegExp`, whose `global` is `boolean`
// (TypeScript relates no `RegExp` to the type), and one not global, fail
// it (O-40; JavaScript runs the cast as nothing, so check 1 counts there,
// row `checked-as`). Each failing check prints its number.
function isGlobal(t: unknown): boolean { return (t as { global: true }).global; }
function main(): number {
  let failures = 0;
  try { isGlobal(/b/); console.log(1); failures++; } catch (e) {}
  if (isGlobal({ global: true }) !== true) { console.log(2); failures++; }
  return failures;
}
