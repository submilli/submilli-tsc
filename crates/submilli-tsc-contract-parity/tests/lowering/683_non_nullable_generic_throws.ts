// throws: TypeError
// A failing run: `t!` of an absent value (INT-073, I-258): the runtime
// checks the assertion and throws a `TypeError` (the operator's O-42, row
// `non-null`); JavaScript throws a `TypeError` too, reading `indexOf` of
// `undefined`.
function a<T extends number[] | undefined>(t: T): number { return t!.indexOf(3); }
function main(): number {
  return a(undefined);
}
