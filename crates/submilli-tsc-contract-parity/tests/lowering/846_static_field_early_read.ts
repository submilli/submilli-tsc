// throws: ReferenceError: Cannot access 'S' before initialization
// The operator's O-164 (row `static-field-early-read`, INT-121): a static
// field read before its initializer has run, by a static initializer that
// runs its class's code, throws (the back end's guard of the static, a
// typed slot holding no `undefined`), where JavaScript reads `undefined`
// (`S.first === "undefined"`) and TypeScript types the read `number`.
class S {
  static first: string = S.describe();
  static later: number = 5;
  static describe(): string {
    return String(S.later);
  }
}
function main(): string {
  return S.first;
}
