// result: 0
// INT-142's behavior review, round 2: an object literal of the shape of a
// written object type (`{ length: 0 }`, `{ length: number }`), lowered
// first, does not decide the written type's test: TypeScript relates no
// string or array to an object literal's type, but relates both to the
// written type (I-673, D-784), so the checked cast and the closure's
// parameter admit them as JavaScript does.
const atModule = { length: 4 };
function zero(): number { const z = { length: 0 }; return z.length; }
function lengthOf(t: unknown): number { return (t as { length: number }).length; }
function main(): number {
  let failures = 0;
  const box = { length: 0 };
  const f = (x: { length: number }): number => x.length;
  if (lengthOf("abc") + zero() !== 3) failures++;
  if (f([1, 2]) + box.length !== 2) failures++;
  if (lengthOf([1]) + atModule.length !== 5) failures++;
  return failures;
}
