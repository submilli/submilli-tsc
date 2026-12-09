// result: 0
// INT-142's review, round 1: a type with an index signature is no weak
// type, however optional its members (TypeScript's `isWeakType`), so a
// string and an array, which share no member with `{ [k: number]: string;
// n?: number }` but fit its index signature, are assignable to it, and a
// checked cast passes them (O-40, I-673, D-784), as an object type and as
// an interface.
interface IX { [k: number]: string; n?: number }
function firstOf(t: unknown): string { return (t as { [k: number]: string; n?: number })[0]; }
function firstOfIX(t: unknown): string { return (t as IX)[0]; }
function main(): number {
  let failures = 0;
  if (firstOf("xy") !== "x") failures++;
  if (firstOf(["p"]) !== "p") failures++;
  if (firstOfIX("ab") !== "a") failures++;
  if (firstOfIX(["q", "r"]) !== "q") failures++;
  return failures;
}
