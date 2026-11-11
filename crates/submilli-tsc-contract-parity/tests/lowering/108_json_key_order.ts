// result: 0
// console: {"b":1,"a":[1,2]}
// JSON.stringify writes an object's keys in the order the object got
// them, which for a parsed object is the text's. Upstream defect, row
// `sorted-keys`: the back end writes them sorted by name.
function main(): number {
  console.log(JSON.stringify(JSON.parse("{\"b\":1,\"a\":[1,2]}")));
  return 0;
}
