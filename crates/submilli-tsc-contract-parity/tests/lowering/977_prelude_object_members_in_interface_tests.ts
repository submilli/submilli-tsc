// result: 0
// I-675 (INT-142, D-784): a member every object has from the prelude's
// `Object` (`toString`, `valueOf`) is no member a wrapper interface's test
// requires: a class instance with `Boolean`'s members is a `Boolean` field's
// value, as TypeScript relates it, and its own `toString` runs.
class CustomBool {
  private readonly flag: boolean;
  constructor(flag: boolean) { this.flag = flag; }
  valueOf(): boolean { return this.flag; }
  toString(): string { return this.flag ? "yes" : "no"; }
}
class Holder { val: Boolean | { flag: boolean }; constructor(val: Boolean | { flag: boolean }) { this.val = val; } }
class BoolHolder extends Holder { val: Boolean; constructor(val: Boolean) { super(val); this.val = val; } }
function main(): number {
  let failures = 0;
  const customTrue = new CustomBool(true);
  const bh = new BoolHolder(customTrue);
  const base: Holder = bh;
  base.val = customTrue;
  if (bh.val.toString() !== "yes") failures++;
  if (bh.val.valueOf() !== true) failures++;
  const plain: unknown = { flag: false };
  base.val = plain as { flag: boolean };
  if ((base.val as { flag: boolean }).flag !== false) failures++;
  return failures;
}
