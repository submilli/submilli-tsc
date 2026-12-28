// result: object:1:3
// `Object.assign` onto a primitive (row `object-assign-primitive-source`,
// O-215; PRF-061): JavaScript assigns onto an object that wraps it, whose
// value is the call's.
function main(): string {
  const r = Object.assign("abc", { a: 1 });
  return typeof r + ":" + String(r.a) + ":" + String(Object.keys(r).length - 1);
}
