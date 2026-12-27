// result: 0
// A regex match is an array of `string | undefined` read at a `string`
// index, as TypeScript's library types it (row `match-array-elements`,
// O-122, PRF-007): iterated, spread, taken apart, passed to its own
// methods and held as such an array, a group that did not take part is the
// `undefined` JavaScript gives; `matchAll`'s and `exec`'s matches too.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function kinds(groups: (string | undefined)[]): string {
  return groups.map((group) => typeof group).join();
}
function count(groups: readonly (string | undefined)[]): number {
  let present = 0;
  for (const group of groups) {
    if (group !== undefined) {
      present += 1;
    }
  }
  return present;
}
function main(): number {
  const m = "a".match(/(b)?a/);
  if (m === null) {
    return 1;
  }
  let iterated = "";
  for (const group of m) {
    iterated += typeof group;
  }
  check(iterated === "stringundefined", 2);
  check(m.map((group) => group ?? "-").join() === "a,-", 3);
  check([...m].map((group) => typeof group).join() === "string,undefined", 4);
  const [whole, ...rest] = m;
  check(whole === "a" && typeof rest[0] === "undefined", 5);
  check(kinds(m) === "string,undefined" && count(m) === 1, 6);
  const words = "ab cd".match(/\w+/g) ?? [];
  let length = 0;
  for (const word of words) {
    length += word?.length ?? 0;
  }
  check(length === 4 && words[1] === "cd", 7);
  const listed: string[] = [...words].filter((word) => word !== undefined);
  check(listed.join("+") === "ab+cd", 8);
  const e = /(a)(x)?/.exec("ab");
  if (e !== null) {
    const [all, first, second] = e;
    check(all + first === "aa" && typeof second === "undefined", 9);
  }
  const pairs: string[] = [];
  for (const found of "a1b2".matchAll(/([a-z])(\d)/g)) {
    pairs.push(found[1] + found[2]);
  }
  check(pairs.join() === "a1,b2", 10);
  m[1] = "w";
  check(m[1] === "w" && count(m) === 2, 11);
  return failed;
}
