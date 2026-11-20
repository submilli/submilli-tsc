// throws: ReferenceError
// A closure of an earlier default that reads a later parameter before
// that one is initialized throws JavaScript's `ReferenceError` (the
// parameter's initialization is in `parameter_initializations`, INT-037).
function f(a = (): number => b, b: number = a()): number {
  return b;
}
function main(): number {
  return f();
}
