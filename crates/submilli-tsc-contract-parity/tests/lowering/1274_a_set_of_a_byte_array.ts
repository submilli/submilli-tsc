// result: 2
// `new Set` of a byte array, which TypeScript types as an `Iterable<number>`
// (met by INT-186). The back end's constructor does not iterate it (I-1708).
function main(): number {
  const bytes: Iterable<number> = new Uint8Array([1, 2]);
  return new Set<number>(bytes).size;
}
