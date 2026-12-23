// result: {"n":1}|{"b":2}
// `JSON.stringify` of a class's instance with an accessor, which is the
// prototype's and no own property (row `json-stringify-class-getter`,
// SUB-2483, I-317: the back end wrote it until `e319ffe7`, INT-150's
// re-pin).
class P {
  n = 1;
  get dbl(): number {
    return this.n * 2;
  }
}
class Q {
  b = 2;
  get a(): number {
    return 1;
  }
  set a(v: number) {
    this.b = v;
  }
}
function main(): string {
  return JSON.stringify(new P()) + "|" + JSON.stringify(new Q());
}
