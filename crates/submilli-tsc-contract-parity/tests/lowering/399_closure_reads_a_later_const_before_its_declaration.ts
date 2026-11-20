// throws: ReferenceError
// A closure called before a later `const` it reads is declared throws
// JavaScript's `ReferenceError` (the operator's O-119; CD-014, INT-040).
function main(): number {
  const read = (): number => late;
  const first = read();
  const late = 1;
  return first + late;
}
