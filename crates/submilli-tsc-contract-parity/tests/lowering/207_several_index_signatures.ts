// result: 0
// A value held at an object type of several index signatures (INT-017,
// D-222, CD-013) and read through each: a number key and a template key
// read through their own signatures, any other key through the string one.
type Table = {
  [key: string]: number | string;
  [key: number]: number;
  [key: `n${string}`]: string;
};
function main(): number {
  const table: Table = { 1: 10, name: "a", other: 5 };
  const byNumber: number = table[1];
  const byTemplate: string = table["name"];
  const byString = table["other"];
  if (byNumber !== 10) return 1;
  if (byTemplate !== "a") return 2;
  if (byString !== 5) return 3;
  table[2] = 20;
  if (table[2] !== 20) return 4;
  return 0;
}
