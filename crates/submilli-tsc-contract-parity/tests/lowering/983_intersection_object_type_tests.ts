// result: 0
// INT-142's review, round 1: an intersection of object types is tested by
// TypeScript's assignability as an object type is (I-673, D-784): a string
// and an array have `length`, and `a` is optional; a number has neither.
// JavaScript runs the cast as nothing, so the number's check counts there
// (1): the throw is O-40's, row `checked-as`.
function lengthOf(t: unknown): number { return (t as { length: number } & { a?: number }).length; }
function main(): number {
  let failures = 0;
  if (lengthOf("abc") !== 3) failures++;
  if (lengthOf([1, 2]) !== 2) failures++;
  if (lengthOf({ length: 7, a: 1 }) !== 7) failures++;
  try { lengthOf(4); failures++; } catch (e) {}
  return failures;
}
