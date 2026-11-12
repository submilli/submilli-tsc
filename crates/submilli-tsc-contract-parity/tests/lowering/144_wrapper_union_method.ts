// result: a
// A method called on a union of a primitive and its wrapper interface:
// each value of `string | String` has `String`'s `toString`. (The back
// end at the pin compiles a module that does not load: the receiver
// arrives as the interface's reference, as for a value typed `String`,
// an upstream defect, row `wrapper-interface-method`.)
function f(x: string | String): string {
  return x.toString();
}
function main(): string {
  return f("a");
}
