// result: 2
// An array is a value of `T & { length: number }`: the refinement's
// object type is one more place of an object type that a built-in value
// enters. (The back end at the pin casts it to the object's
// representation, which an array fails: the upstream defect of row
// `built-in-object-slot`.)
function withLength<T>(x: T & { length: number }): number {
  return 2;
}
function main(): number {
  return withLength("a,b".split(","));
}
