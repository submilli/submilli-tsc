// result: yes
// A prelude wrapper of a primitive (`Boolean`) held at a field that a
// subclass narrows (INT-009, upstream's fixture
// `wrapper_interface_methods.ts`): a value of `Boolean` is the primitive
// or an object with its members, so the wrapper's runtime test admits a
// class instance that has them (upstream's `is_wrapper_interface`), and
// the subclass's guard passes the `CustomBool` written through the base.
class CustomBool {
  private readonly flag: boolean;
  constructor(flag: boolean) { this.flag = flag; }
  valueOf(): boolean { return this.flag; }
  toString(): string { return this.flag ? "yes" : "no"; }
  toJson(): string { return this.flag ? "true" : "false"; }
}
class Holder { val: Boolean | { flag: boolean }; constructor(val: Boolean | { flag: boolean }) { this.val = val; } }
class BoolHolder extends Holder { val: Boolean; constructor(val: Boolean) { super(val); this.val = val; } }
function main(): string {
  const customTrue = new CustomBool(true);
  const bh = new BoolHolder(customTrue);
  const base: Holder = bh;
  base.val = customTrue;
  return bh.val.toString();
}
