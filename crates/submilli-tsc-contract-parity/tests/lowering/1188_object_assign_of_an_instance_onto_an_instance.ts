// result: 1:3
// `Object.assign` of a class's instance onto another's (row
// `object-assign-instance-source`, O-217; PRF-061): JavaScript writes the
// source's own fields, and a call finds the target's own method, on its own
// `this`.
class P {
  x = 1;
  m(): number {
    return this.x;
  }
}
class Q extends P {
  z = 4;
  m(): number {
    return 9;
  }
}
function main(): string {
  const over = Object.assign(new P(), new Q()).m();
  return String(over) + ":" + String(Object.assign(new P(), new P(), { x: 3 }).m());
}
