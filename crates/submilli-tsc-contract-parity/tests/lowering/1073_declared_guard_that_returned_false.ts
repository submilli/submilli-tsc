// result: 5,3
// A read where a type guard of the global scope returned false
// (`Array.isArray`): a declared guard is its declaration's, as every declared
// type is (row `guard-false-branch` holds the functions the script writes).
function f(v: number | number[]): number {
  if (Array.isArray(v)) {
    return v.length;
  }
  return v + 1;
}
function main(): string {
  return String(f(4)) + "," + String(f([1, 2, 3]));
}
