// result: a
// A method called on a union of a primitive and its wrapper interface:
// each value of `string | String` has `String`'s `toString`. (Until
// `b13b1727` the back end compiled a module that did not load: the
// receiver arrived as the interface's reference, as for a value typed
// `String`; row `wrapper-interface-method`, SUB-2266.)
function f(x: string | String): string {
  return x.toString();
}
function main(): string {
  return f("a");
}
