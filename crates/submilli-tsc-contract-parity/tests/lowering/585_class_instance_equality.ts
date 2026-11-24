// result: 0
// `===` on two instances of a class (INT-024) is the runtime's structural
// equality, the operator's O-125 (row `structural-equality`): two
// instances of equal fields are equal, where JavaScript compares them by
// identity (so check 1 states the runtime's result, not node's: the one
// difference the row approves); instances of other fields differ, and an
// instance is itself.
class P {
  constructor(public x: number, public y: string) {}
}
function main(): number {
  const a = new P(1, "s");
  const b = new P(1, "s");
  if (!(a === b)) return 1;
  if (a === new P(2, "s")) return 2;
  const same = a;
  if (!(same === a)) return 3;
  return 0;
}
