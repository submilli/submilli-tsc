// result: 4|true|3.0
// An operand and a receiver of `NonNullable<T>` (`t!`), `T` bounded by
// `number | undefined` (I-213, INT-050): viewed through the base
// constraint, a number.
function plus<T extends number | undefined>(t: T): number {
  return t! + 1;
}
function less<T extends number | undefined>(t: T): boolean {
  return t! < 3;
}
function fixed<T extends number | undefined>(t: T): string {
  return t!.toFixed(1);
}
function main(): string {
  return plus(3) + "|" + less(2) + "|" + fixed(3);
}
