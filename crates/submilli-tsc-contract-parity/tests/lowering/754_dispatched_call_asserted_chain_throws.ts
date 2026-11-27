// throws: TypeError
// A dispatched call that an asserted chain goes on after, where no value
// holds a function (INT-084, D-502, behavior review round 1): the `!` of the
// chain's `undefined` throws a `TypeError` (O-42; JavaScript throws one at
// the call of `undefined`).
class P {
  m = (i: number): number => i + 1;
}
class Q {
  k?(): P {
    return new P();
  }
}
class R {
  k?: () => P;
}
function asserted(u: Q | R): number {
  return (u.k?.().m!)(5);
}
function main(): number {
  return asserted(new Q()) + asserted(new R());
}
