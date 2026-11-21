// result: 0
// A tagged template's template object (INT-045, CD-016): one object per
// site, the same at each evaluation (in a loop, in a function called
// twice, in a closure made at each call), another at another site with
// the same strings; its elements the cooked strings, `undefined` where an
// escape is invalid (row `template-invalid-escape`), and its hidden `raw`
// the raw strings, which `in` sees and `Object.keys`, `JSON.stringify`
// and a spread do not.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function id(s: readonly string[], ...v: unknown[]): readonly string[] {
  return s;
}
function one(): readonly string[] {
  return id`a`;
}
function two(): readonly string[] {
  return id`a`;
}
const make = () => () => id`z${1}`;
function rawOf(value: unknown): unknown {
  if (typeof value === "object" && value !== null && "raw" in value) {
    return value.raw;
  }
  return "missing";
}
function main(): number {
  // `===` of two arrays compares their elements in `submilli` mode (row
  // `structural-equality`, O-125), so identity is `Object.is`.
  check(Object.is(one(), one()), 1);
  check(!Object.is(one(), two()), 2);
  let last: readonly string[] = [];
  let same = true;
  let i = 0;
  while (i < 3) {
    const s = id`loop`;
    if (i > 0 && !Object.is(s, last)) {
      same = false;
    }
    last = s;
    i++;
  }
  check(same, 3);
  check(Object.is(make()(), make()()), 4);
  const s = id`a\n${1}b${2}`;
  check(s.length === 3, 5);
  check(JSON.stringify(s) === "[\"a\\n\",\"b\",\"\"]", 6);
  check(Object.keys(s).join(",") === "0,1,2", 7);
  check([...s].length === 3, 8);
  check("raw" in s, 9);
  check(Object.hasOwn(s, "raw"), 10);
  const raw = rawOf(s);
  check(JSON.stringify(raw) === "[\"a\\\\n\",\"b\",\"\"]", 11);
  check(rawOf(raw) === "missing", 12);
  check(Object.is(raw, rawOf(id`a\n${1}b${2}`)) === false, 13);
  check(Object.is(rawOf(one()), rawOf(one())), 14);
  const bad = id`\unicode${1}\x4`;
  check(String(bad[0]) === "undefined" && String(bad[1]) === "undefined", 15);
  check(JSON.stringify(rawOf(bad)) === "[\"\\\\unicode\",\"\\\\x4\"]", 16);
  check(id`\uD800`[0].charCodeAt(0) === 0xd800 && id`\uD800`[0].length === 1, 17);
  check(id`\u{1F600}`[0] === "😀", 18);
  return failed;
}
