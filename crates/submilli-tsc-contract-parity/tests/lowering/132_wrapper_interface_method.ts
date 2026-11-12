// result: 5.0
// A value typed by the prelude's `Number` is the number: a method of it is
// the number's. Upstream defect, row `wrapper-interface-method`: the
// method's body expects the number and the receiver arrives as the
// interface's reference, so the module the back end emits does not load.
function main(): string {
  const n: Number = 5;
  return n.toFixed(1);
}
