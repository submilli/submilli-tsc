// throws: ReferenceError
// A closure called before a later `const` that its parameter's default
// reads is declared throws JavaScript's `ReferenceError` (CD-014,
// INT-040).
function main(): number {
  const read = (n: number = late): number => n;
  const first = read();
  const late = 1;
  return first + late;
}
