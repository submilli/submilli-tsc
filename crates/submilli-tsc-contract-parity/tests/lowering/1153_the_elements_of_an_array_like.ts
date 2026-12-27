// result: 7,8|7
// The elements an array-like holds by index (row `array-like-elements`,
// PRF-009): the pinned prelude's `Array.from` takes a `{ length }` and reads
// no element of it (SUB-2850).
interface Keyed {
  length: number;
  [key: string]: number | undefined;
}
function main(): string {
  const keyed: Keyed = { length: 2, "0": 7, "1": 8 };
  const indexed = { length: 1, "0": 7 };
  return `${Array.from(keyed).join()}|${Array.from(indexed).join()}`;
}
