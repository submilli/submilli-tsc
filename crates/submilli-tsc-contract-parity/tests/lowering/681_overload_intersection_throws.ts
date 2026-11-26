// throws: Error: t2
// A failing run through a call of a value of an intersection of function
// types (INT-073, I-249).
type F = ((x: number) => number) & ((x: string) => string);
function main(): number {
  const k: F = (x: number | string): never => { throw new Error("t" + String(x)); };
  return k(2);
}
