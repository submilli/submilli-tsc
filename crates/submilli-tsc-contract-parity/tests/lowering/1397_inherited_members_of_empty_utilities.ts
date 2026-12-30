// result: function,function / function3,functionundefined
// A member every object inherits from `Object.prototype`, read of an empty
// object of a utility that makes the members of a primitive's or an array's
// object type optional (INT-101): the inherited method, not `undefined`.
function template<T extends number>(o: { [K in keyof T]?: () => string }): string {
  return typeof o.toString;
}
function templateOfEmpty<T extends number>(): string {
  const o: { [K in keyof T]?: () => string } = {};
  return template<T>(o);
}
function inPlace<T extends string[] | string>(o: { [K in keyof T]?: T[K] }): string {
  return typeof o.toString + String(o.length);
}
function inPlaceOfEmpty<T extends string[] | string>(): string {
  const o: { [K in keyof T]?: T[K] } = {};
  return inPlace<T>(o);
}
function main(): string {
  return template<number>(3) + "," + templateOfEmpty<number>() + " / " + inPlace<string>("xyz") + "," + inPlaceOfEmpty<string>();
}
