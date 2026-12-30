// result: 1
// A member called through a type parameter whose bound is an interface
// of another type parameter, where the call infers both: TypeScript
// infers `unknown` and `Iterator<number>`. (The back end built
// no descriptor for the bound at the inferred argument before
// `submilli-engine` 0.6.8, SUB-2270, row `generic-bound-descriptor`.)
function step<T, I extends Iterator<T>>(it: I): number {
  it.next();
  return 1;
}
function main(): number {
  return step("x,y".split(",").keys());
}
