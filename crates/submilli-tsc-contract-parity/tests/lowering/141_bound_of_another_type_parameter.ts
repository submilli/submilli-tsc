// result: 1
// A member called through a type parameter whose bound is an interface
// of another type parameter, where the call infers both: TypeScript
// infers `unknown` and `Iterator<number>`. (The back end at the pin
// fails in codegen, "type descriptor allocated": it builds no descriptor
// for the bound at the inferred argument, an upstream defect, row
// `generic-bound-descriptor`.)
function step<T, I extends Iterator<T>>(it: I): number {
  it.next();
  return 1;
}
function main(): number {
  return step("x,y".split(",").keys());
}
