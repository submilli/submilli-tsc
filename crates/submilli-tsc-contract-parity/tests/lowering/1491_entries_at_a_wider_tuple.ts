// result: 0
// The pairs that `Object.entries` makes are its result's alone, so an array of
// `[string, string]` is taken where a `[string, unknown]` or a wider union is
// (INT-545, D-2031): declared, returned, given and spread. The values of the
// record are copied, and a write into a pair reaches no other place.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function pairs(of: Record<string, string>): [string, unknown][] {
  return Object.entries(of);
}
function swap(list: [string, string | number][]): string {
  for (const pair of list) {
    pair[1] = pair[0].length;
  }
  list.push(["z", "last"]);
  return JSON.stringify(list);
}
function main(): number {
  const of: Record<string, string> = { a: "x", bb: "y" };
  const list: [string, unknown][] = Object.entries(of);
  list[0][1] = 5;
  check(JSON.stringify(list) === '[["a",5],["bb","y"]]', 1);
  check(JSON.stringify(of) === '{"a":"x","bb":"y"}', 2);
  check(JSON.stringify(pairs(of)) === '[["a","x"],["bb","y"]]', 3);
  check(swap(Object.entries(of)) === '[["a",1],["bb",2],["z","last"]]', 4);
  const more: [string, string | boolean][] = [...Object.entries(of), ["c", true]];
  more[1][1] = false;
  check(JSON.stringify(more) === '[["a","x"],["bb",false],["c",true]]', 5);
  const some: [string, string | null][] = Object.entries(of).filter((pair) => pair[0].length > 1);
  some[0][1] = null;
  check(JSON.stringify(some) === '[["bb",null]]', 6);
  const numbers: number[] = Object.values({ a: 1, b: 2 });
  let sum = 0;
  for (const [key, n] of Object.entries({ a: 1, b: 2 })) {
    sum += n + key.length;
  }
  check(sum === 5 && numbers[1] === 2, 7);
  const all: [string, unknown][] = [["h", 1], ...Object.entries(of)];
  all.push(...Object.entries(of));
  for (const pair of Object.entries(of)) {
    all.push(pair);
  }
  Object.entries(of).forEach((pair) => {
    all.push(pair);
  });
  for (const pair of all) {
    pair[1] = 0;
  }
  check(all.length === 9 && JSON.stringify(all[8]) === '["bb",0]', 8);
  const found: [string, unknown] | undefined = Object.entries(of).find(([key]) => key === "bb");
  check(JSON.stringify(found) === '["bb","y"]', 9);
  check(of["a"] === "x" && of["bb"] === "y", 10);
  return failed;
}
