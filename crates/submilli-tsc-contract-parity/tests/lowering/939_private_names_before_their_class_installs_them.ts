// result: 0
// A subclass's private names before its constructor installs them, in
// its base's constructor, which calls an override (INT-130): JavaScript
// installs them after `super()` returns, so a brand check is `false`, and
// a read, a write, a call and an auto-accessor's halves throw a
// `TypeError` there. An upstream defect (I-576, SUB-2618; row
// `instance-field-early-read-default`): the back end's instance has them
// from its allocation.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function throws(run: () => unknown): boolean {
  try {
    run();
    return false;
  } catch (e) {
    return e instanceof TypeError;
  }
}
class Base {
  early: boolean[] = [];
  constructor() {
    this.early = this.probe();
  }
  probe(): boolean[] {
    return [];
  }
}
class Late extends Base {
  #z: number = 2;
  accessor x = 3;
  #m(): number {
    return 7;
  }
  override probe(): boolean[] {
    return [
      #z in this,
      throws(() => this.#z),
      throws(() => {
        this.#z = 5;
      }),
      throws(() => this.#m()),
      throws(() => this.x),
      throws(() => {
        this.x = 5;
      }),
    ];
  }
}
function main(): number {
  const late = new Late();
  const early = late.early;
  check(early[0] === false, 1);
  check(early[1] === true, 2);
  check(early[2] === true, 3);
  check(early[3] === true, 4);
  check(early[4] === true, 5);
  check(early[5] === true, 6);
  const after = late.probe();
  check(after[0] === true && after[1] === false && after[3] === false, 7);
  return failed;
}
