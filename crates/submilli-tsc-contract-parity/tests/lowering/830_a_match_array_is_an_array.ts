// result: 0
// A regex match array is an array to `Array.isArray` (the dispatch's test
// of the arrays of a union, INT-120), and reads its elements as one.
function isArray(x: unknown): boolean { return Array.isArray(x); }
function second(x: string[] | RegExpMatchArray): string { return x[1]; }
function count(x: string[] | RegExpMatchArray): number { return x.length; }
function main(): number {
  const m = "ab".match(/(a)(b)/);
  if (m === null) { return 1; }
  if (!isArray(m)) { return 2; }
  if (!Array.isArray(m)) { return 3; }
  if (second(m) !== "a") { return 4; }
  if (second(["p", "q"]) !== "q") { return 5; }
  if (count(m) !== 3) { return 6; }
  const each = "xyx".match(/x/g);
  if (each === null || !isArray(each)) { return 7; }
  if (isArray({ length: 0 })) { return 8; }
  return 0;
}
