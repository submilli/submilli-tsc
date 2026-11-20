// throws: ReferenceError
// A closure passed to a method that calls it at once reads a `const`
// declared after the call: JavaScript's `ReferenceError` (CD-014,
// INT-040).
function main(): number {
  const xs = [1, 2].map((v: number): number => v + late);
  const late = 1;
  return xs[0];
}
