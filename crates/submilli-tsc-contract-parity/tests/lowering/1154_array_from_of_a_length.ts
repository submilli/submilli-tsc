// result: 0,1,2|2|undefined|2
// `Array.from` of a `{ length }` at element types that hold `undefined` (row
// `array-from-array-like`, O-124, PRF-009): the callback builds each element
// from its index, or the array holds `undefined`.
function main(): string {
  const built = Array.from({ length: 3 }, (_, i) => i);
  const optional: (number | undefined)[] = Array.from({ length: 2 });
  const read = Array.from({ length: 1 }, (v: number | undefined) => typeof v);
  const mixed: string[] | { length: number } = built.length > 2 ? { length: 2 } : ["a"];
  return [built.join(), optional.length, read.join(), Array.from<unknown>(mixed).length].join("|");
}
