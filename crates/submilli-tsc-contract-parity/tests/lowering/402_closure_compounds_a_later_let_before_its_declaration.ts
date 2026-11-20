// throws: ReferenceError
// A closure's compound write of a later `let` before its declaration has
// run reads the local first, so it throws JavaScript's `ReferenceError`
// before the value is computed (CD-014, INT-040).
function value(): number {
  console.log("value");
  return 9;
}
function main(): number {
  const add = (): void => {
    late += value();
  };
  add();
  let late = 2;
  return late;
}
