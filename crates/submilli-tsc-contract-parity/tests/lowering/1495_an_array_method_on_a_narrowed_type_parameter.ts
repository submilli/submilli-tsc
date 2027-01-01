// result: 2,1,1-2,4,0
// A method of an array on a value of a type parameter that a test narrows to an
// array (I-2548, SUB-2910): the module loads since
// `submilli-engine` 0.6.9.
function size<T>(t: T): number {
  if (Array.isArray(t)) {
    return t.slice().length;
  }
  return 0;
}
function at<T>(t: T, of: unknown): number {
  return Array.isArray(t) ? t.indexOf(of) : -1;
}
function joined<T>(t: T): string {
  return Array.isArray(t) ? t.join("-") : "";
}
function longer<T>(t: T): number {
  return Array.isArray(t) ? t.concat([0, 0]).length : 0;
}
function main(): string {
  const xs = [1, 2];
  return [size(xs), at(xs, 2), joined(xs), longer(xs), size("ab")].join();
}
