// result: 2
// console: 9007199254740991
// console: true
// console: 9007199254740991
// console: true
// console: 3
// console: 3
// A property by its interface's dispatch. A constant of an interface of
// static dispatch (`NumberConstructor`) read from a name: a local that
// holds the value, or a value of a type parameter through its bound, with
// `.` or `?.` (the two are one read: a bound holds no null or undefined).
// A getter (`length`) read from a computed value. The calls that compute
// a value run once each. (A constant read from a computed value: script
// 94.)
let calls = 0;
function nums(): NumberConstructor {
  calls = calls + 1;
  return Number;
}
function text(): string {
  calls = calls + 1;
  return "abc";
}
function largest<T extends NumberConstructor>(n: T): number {
  return n.MAX_SAFE_INTEGER;
}
function smallest<T extends NumberConstructor>(n: T): number {
  return n?.EPSILON;
}
function size<T extends string>(x: T): number {
  return x?.length;
}
function main(): number {
  const c = nums();
  console.log(c.MAX_SAFE_INTEGER);
  console.log((c).EPSILON > 0);
  console.log(largest(Number));
  console.log(smallest(Number) > 0);
  console.log(text().length);
  console.log(size("abc"));
  return calls;
}
