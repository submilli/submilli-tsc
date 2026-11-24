// throws: ReferenceError: Cannot access 'Late' before initialization
// A static accessor's property read before its class is declared: the
// class's binding is not initialized yet, so JavaScript throws there, as
// for any use of the class (its getter is one of its statics).
function early(): number {
  return Late.x;
}
const v = early();
class Late {
  static get x(): number {
    return 1;
  }
}
function main(): number {
  return v;
}
