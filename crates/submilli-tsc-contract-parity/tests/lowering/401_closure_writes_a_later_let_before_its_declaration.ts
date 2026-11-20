// console: value
// throws: ReferenceError
// A closure's write of a later `let` before its declaration has run throws
// JavaScript's `ReferenceError` once the value is computed (CD-014,
// INT-040).
function value(): number {
  console.log("value");
  return 9;
}
function main(): number {
  const write = (): void => {
    late = value();
  };
  write();
  let late = 2;
  return late;
}
