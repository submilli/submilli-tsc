// result: 0
// I-673, I-679 (INT-142, D-784, D-785): a checked cast to an object type the
// script writes (`{ length: number }`) tests the value by TypeScript's
// assignability (O-40): a string, an array, a function and a regular
// expression have the members, a number has not. An interface without a
// call signature whose members a function has holds a function; a weak
// type a function shares no property with (TS2559) does not. JavaScript
// runs each cast as nothing, so its two `catch` checks count there (2):
// the throws are O-40's, row `checked-as`.
interface Len { length: number }
interface Sized { length?: number; label?: string }
function lengthOf(t: unknown): number { return (t as { length: number }).length; }
function sourceOf(t: unknown): string { return (t as { source: string }).source; }
function lenOf(t: unknown): number { return (t as Len).length; }
function main(): number {
  let failures = 0;
  if (lengthOf("abc") !== 3) failures++;
  if (lengthOf([1, 2]) !== 2) failures++;
  if (lengthOf((a: number, b: number): number => a + b) !== 2) failures++;
  if (sourceOf(/ab/) !== "ab") failures++;
  try { lengthOf(5); failures++; } catch (e) { }
  if (lenOf((n: number): number => n) !== 1) failures++;
  if (lenOf("xy") !== 2) failures++;
  const f: unknown = (n: number): number => n;
  try { const s = f as Sized; if (s.label !== undefined) failures++; failures++; } catch (e) { }
  const g: unknown = "abc";
  if ((g as Sized).length !== 3) failures++;
  return failures;
}
