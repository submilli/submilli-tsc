// throws: ReferenceError
// A closure of a `for…of`'s value that reads the loop's variable, called
// there, throws `ReferenceError` (INT-072, D-453, I-283).
function main(): number {
  let s = 0;
  for (const x of (() => { const f = (): number => x; return [f()]; })()) s += x;
  return s;
}
