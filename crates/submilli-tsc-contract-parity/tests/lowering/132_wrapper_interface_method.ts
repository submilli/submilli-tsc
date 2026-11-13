// result: 5.0
// A value typed by the prelude's `Number` is the number: a method of it is
// the number's. Until `b13b1727` the method's body expected the number and
// the receiver arrived as the interface's reference, so the module did not
// load (row `wrapper-interface-method`, SUB-2266).
function main(): string {
  const n: Number = 5;
  return n.toFixed(1);
}
