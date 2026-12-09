// result: 0
// INT-142's behavior review, round 2: an intersection is weak only where
// each of its parts is (TypeScript's `isWeakType`): `{ zz?: number } &
// Empty`, whose `Empty` has no member, is no weak type, so TypeScript
// relates a number to it (each part on its own), and the checked cast
// passes it (O-40, I-673, D-784), where the weak `{ zz?: number }` alone
// would refuse it (TS2559; JavaScript runs either cast as nothing).
interface Empty {}
function f(x: unknown): number { const o = x as { zz?: number } & Empty; return 1; }
function main(): number {
  let failures = 0;
  if (f(5) !== 1) failures++;
  if (f("s") !== 1) failures++;
  return failures;
}
