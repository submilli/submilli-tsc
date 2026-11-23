// result: 0
// A pattern's rests (INT-061, D-388, D-389): an array rest of a tuple with
// optional elements or of a union (its elements from the position, as
// `slice` gives them, viewed as TypeScript's rest type); an object rest of
// a union (its members' fields merged, each checked), of a type with an
// index signature (the record less the names), of a union with one, and
// beside a computed key of literal types (the name the key has at run
// time left out), of a type parameter's value (`Omit<T, "a">`); an array
// rest of a `Uint8Array` and of a match array (their elements collected);
// a union's rest keeps a field set to `undefined` and one outside its
// type; a rest beside a key of no literal type, or beside keys of
// literals past 64 rests, copied entry by entry and viewed as its type
// (D-393, D-395); in binding and assignment patterns.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function tuples(u: [number, string] | [boolean], t: [number, string?, boolean?]): string {
  const [a, ...r] = u;
  const [b, ...q] = t;
  let c: number = 0;
  let w: [(string | undefined)?, (boolean | undefined)?] = [];
  [c, ...w] = t;
  return `${a}${JSON.stringify(r)}${b}${JSON.stringify(q)}${c}${JSON.stringify(w)}${q.length}${w.length}`;
}
function arrays(u: readonly number[] | string[]): string {
  const [, ...r] = u;
  let s: (string | number)[] = [];
  [...s] = u;
  return JSON.stringify(r) + JSON.stringify(s);
}
function objects(r: { a: number; [k: string]: number }, u: { a: number; b: number } | { a: number; c: string }): string {
  const { a, ...rest } = r;
  let x = 0;
  let y: { [k: string]: number } = {};
  ({ a: x, ...y } = r);
  let w: { b: number } | { c: string } = { b: 0 };
  ({ a: x, ...w } = u);
  const { a: ua, ...urest } = u;
  return `${a}${JSON.stringify(rest)}${x}${JSON.stringify(y)}${JSON.stringify(w)}${ua}${JSON.stringify(urest)}`;
}
function indexedUnions(u: { a: number; [k: string]: number } | { a: number; b: number }, v: Record<string, number> | Record<string, string>): string {
  const { a, ...rest } = u;
  const { x, ...others } = v;
  return `${a}${JSON.stringify(rest)}${x}${JSON.stringify(others)}`;
}
function keyed(o: { a: number; b: number; c: number }, k: "a" | "b", n: 0 | 1, t: { 0: string; 1: string; x: number }): string {
  const { [k]: v, ...rest } = o;
  const { [n]: m, ...others } = t;
  let z = 0;
  let left: { c: number } = { c: 0 };
  ({ [k]: z, ...left } = o);
  return `${v}${JSON.stringify(rest)}${m}${JSON.stringify(others)}${z}${JSON.stringify(left)}`;
}
function generic<T extends { a: number; b: number }>(t: T, k: "a" | "b"): string {
  const { [k]: v, ...rest } = t;
  let x = 0;
  let r: Omit<T, "a"> = t;
  ({ a: x, ...r } = t);
  return `${v}${JSON.stringify(rest)}${x}${JSON.stringify(r)}`;
}
function collected(u: Uint8Array, m: RegExpMatchArray): string {
  const [a, ...r] = u;
  const [whole, ...groups] = m;
  let b = 0;
  let q: number[] = [];
  [b, ...q] = u;
  return `${a}${JSON.stringify(r)}${whole}${JSON.stringify(groups)}${b}${JSON.stringify(q)}`;
}
function unionFields(v: { kind: "a"; x?: number } | { kind: "b"; y: string }): string {
  const { kind, ...rest } = v;
  return `${kind}:${Object.keys(rest).join()}:${"x" in rest}`;
}
function dictionaries(o: Record<string, number>, k: string, n: number): string {
  const { a, [k]: v, ...rest } = o;
  let w = 0;
  let others: Record<string, number> = {};
  ({ [n]: w, ...others } = o);
  return `${a}${v}${JSON.stringify(rest)}${w}${JSON.stringify(others)}`;
}
const dictionary: Record<string, number> = { x: 1, y: 2 };
const dropped: string = "y";
const { [dropped]: droppedValue, ...kept } = dictionary;
function fielded(o: { a: number; [n: number]: string }, k: number): string {
  const { [k]: v, ...rest } = o;
  return `${v}${rest.a}${JSON.stringify(rest)}`;
}
type Nine = { k0: number; k1: number; k2: number; k3: number; k4: number; k5: number; k6: number; k7: number; k8: number };
type Eight = "k0" | "k1" | "k2" | "k3" | "k4" | "k5" | "k6" | "k7";
function many(o: Nine, a: Eight, b: Eight, c: "k8" | "k0"): string {
  const { [a]: x, [b]: y, [c]: z, ...rest } = o;
  return `${x}${y}${z}${JSON.stringify(rest)}`;
}
function main(): number {
  check(tuples([1, "x"], [1]) === `1["x"]1[]1[]00`, 1);
  check(tuples([true], [2, "y", false]) === `true[]2["y",false]2["y",false]22`, 2);
  check(arrays([1, 2]) + arrays(["a"]) === `[2][1,2][]["a"]`, 3);
  check(objects({ a: 1, b: 2 }, { a: 3, c: "q" }) === `1{"b":2}3{"b":2}{"c":"q"}3{"c":"q"}`, 4);
  check(indexedUnions({ a: 1, c: 2 }, { x: 1, y: 2 }) + indexedUnions({ a: 3, b: 4 }, { x: "p", z: "q" }) === `1{"c":2}1{"y":2}3{"b":4}p{"z":"q"}`, 5);
  check(keyed({ a: 1, b: 2, c: 3 }, "a", 1, { 0: "z", 1: "o", x: 5 }) === `1{"b":2,"c":3}o{"0":"z","x":5}1{"b":2,"c":3}`, 6);
  check(keyed({ a: 1, b: 2, c: 3 }, "b", 0, { 0: "z", 1: "o", x: 5 }) === `2{"a":1,"c":3}z{"1":"o","x":5}2{"a":1,"c":3}`, 7);
  check(generic({ a: 1, b: 2 }, "a") + generic({ a: 1, b: 2 }, "b") === `1{"b":2}1{"b":2}2{"a":1}1{"b":2}`, 8);
  const match = "ab".match(/(a)(b)/);
  check(match !== null && collected(new Uint8Array([1, 2, 3]), match) === `1[2,3]ab["a","b"]1[2,3]`, 9);
  check(unionFields({ kind: "a", x: undefined }) + "|" + unionFields({ kind: "b", y: "q" }) === "a:x:true|b:y:false", 10);
  check(dictionaries({ a: 1, b: 2, 3: 4 }, "b", 3) === `12{"3":4}4{"a":1,"b":2}`, 11);
  check(droppedValue === 2 && JSON.stringify(kept) === `{"x":1}`, 12);
  check(fielded({ a: 1, 0: "x", 1: "y" }, 0) === `x1{"1":"y","a":1}`, 13);
  const nine: Nine = { k0: 0, k1: 1, k2: 2, k3: 3, k4: 4, k5: 5, k6: 6, k7: 7, k8: 8 };
  check(many(nine, "k1", "k2", "k8") === `128{"k0":0,"k3":3,"k4":4,"k5":5,"k6":6,"k7":7}`, 14);
  return failed;
}
