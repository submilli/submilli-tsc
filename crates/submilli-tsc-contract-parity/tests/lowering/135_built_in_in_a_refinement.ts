// result: 2
// An array is a value of `T & { length: number }`: the refinement's
// object type is one more place of an object type that a built-in value
// enters. (Until `00c48549`, INT-041's re-pin, the back end cast it to
// the object's representation, which an array fails: SUB-2263, row
// `built-in-object-slot`.)
function withLength<T>(x: T & { length: number }): number {
  return 2;
}
function main(): number {
  return withLength("a,b".split(","));
}
