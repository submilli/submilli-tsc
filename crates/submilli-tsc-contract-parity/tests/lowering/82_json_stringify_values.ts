// result: 5
// console: 5
// console: {"a":1,"b":[1,2]}
// console: {}
// console: "a\"b"
// console: true
// console: 1.5
// console: 1
// console: "s"
// console: {}
// console: 1
// console: 7
// console: true
// console: null
// JSON.stringify of each kind of value the subset has: an `unknown` value
// (a parsed object, its keys in the text's order; an order the back end
// does not keep: script 108), an interface value, a string, a boolean, a
// number, a value of a type parameter; and its result used as the string
// its type says.
function show<T>(x: T): string {
  return JSON.stringify(x);
}
function size(s: string): number {
  return s.length;
}
function main(): number {
  const u: unknown = 5;
  console.log(JSON.stringify(u));
  console.log(JSON.stringify(JSON.parse("{\"a\":1,\"b\":[1,2]}")));
  console.log(JSON.stringify(console));
  console.log(JSON.stringify("a\"b"));
  console.log(JSON.stringify(true));
  console.log(JSON.stringify(1.5));
  console.log(show(1));
  console.log(show("s"));
  console.log(show(console));
  const s: string = JSON.stringify(u);
  console.log(s.length);
  console.log(size(JSON.stringify(JSON.parse("[1,2,3]"))));
  console.log(JSON.stringify(u) === "5");
  let t = "";
  t = JSON.stringify(JSON.parse("null"));
  console.log(t);
  return JSON.stringify(JSON.parse("\"abc\"")).length;
}
