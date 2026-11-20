// throws: ReferenceError
// A closure's `++` of a later `let` before its declaration has run throws
// JavaScript's `ReferenceError` (CD-014, INT-040).
function main(): number {
  const bump = (): number => late++;
  const first = bump();
  let late = 2;
  return first + late;
}
