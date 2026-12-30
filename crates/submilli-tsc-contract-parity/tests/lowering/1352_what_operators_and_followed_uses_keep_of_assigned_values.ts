// result: number3stringx1,x12,x121,x1212730|30|x12127 stringaanumber35number67|6|3|5 5a12string|3 416NaN3TypeErrorbigint stringaa|9a9|qyz3objecttrue stringbnumber 4|4|12|60|6|5 a1number,function number
// What an operator gives of a text, an object or a `bigint` that an
// `Object.assign`'s value holds where TypeScript has a `number`, and a
// `Record`'s value that is followed to where it is read (PRF-257).
const list: number[] = [1, 2, 3];
const marks: Record<string, number> = { q: 4, y: 6 };
const yes = (): boolean => true;
const no = (): boolean => false;
// The value of the operator itself, by what is held at the key.
function sums(i: number, text: number): string {
  const r = Object.assign({ 5: "x" as string | number }, list);
  const out: string[] = [];
  const a = (r[i] += 1);
  const b = (r[text] += 1);
  out.push(`${typeof a}${a}${typeof b}${b}`);
  yes() && (r[text] += 2);
  no() ? (r[i] += 10) : (r[i] += 20);
  for (let n = 0; n < 2; n++, r[text] += n) {
    out.push(`${r[text]}`);
  }
  function add<N extends number>(n: N): string {
    return `${(r[text] += n)}${(r[i] += n)}`;
  }
  out.push(add(7));
  return `${out.join(",")}|${r[i]}|${r[text]}`;
}
function choices(k: string, text: string): string {
  const r = Object.assign({ z: "a" as string | number, w: "" as string | number }, marks);
  const a = (r[text] ||= 1);
  const b = (r[text] ??= 2);
  const c = (r["w" as string] ||= 3);
  const d = (r[k] &&= 5);
  const e = (r[text] &&= 6);
  const f = (r["new" as string] ??= 7);
  return `${typeof a}${a}${b}${typeof c}${c}${d}${typeof e}${e}${f}|${r.z}|${r.w}|${r[k]}`;
}
// Of a `Record`'s value, however it is read elsewhere.
function counted(k: string, text: string): string {
  const r = Object.assign({ z: "a" as string | number }, marks);
  r[k] += 1;
  r[text] += 1;
  const n = (r[text] += 2);
  const held: Record<string, number> = r;
  return `${r[k]}${r[text]}${typeof n}|${Object.keys(held).length}`;
}
// ToPrimitive of an object, and the error of a `bigint` beside a number.
function converted(one: number, five: number): string {
  const o = Object.assign({ 5: { valueOf: () => 40 } as number | { valueOf(): number } }, list);
  const p = Object.assign({ 5: [7] as number | number[] }, list);
  const q = Object.assign({ 5: { a: 1 } as number | { a: number } }, list);
  const g = Object.assign({ 5: 3n as number | bigint }, list);
  o[five]++;
  p[five] -= 1;
  q[five]++;
  g[one] += 1;
  let thrown = "";
  try {
    g[five] += 1;
  } catch (e) {
    thrown = e instanceof TypeError ? "TypeError" : "another";
  }
  return `${o[five]}${p[five]}${q[five]}${g[one]}${thrown}${typeof g[five]}`;
}
// The value goes to another name, a copy, a function and its caller.
function show(o: Record<string, number>): string {
  const found: string[] = [];
  for (const k in o) {
    found.push(k);
  }
  const copy = { ...o };
  return `${found.sort().join("")}${Object.keys(copy).length}${typeof o}${"q" in o}`;
}
const again = (depth: number, o: Record<string, number>): string =>
  depth > 0 ? again(depth - 1, o) : show(o);
function followed(j: string, k: string): string {
  const target = { z: "a" as string | number };
  const r = Object.assign(target, marks);
  const other = r;
  other[j] = other[k];
  const copy = { ...r };
  copy[k] = 9;
  copy["n" as string] = copy[j];
  return `${typeof r[j]}${r[j]}${target.z}|${copy[k]}${copy["n" as string]}${copy.z}|${again(2, r)}`;
}
function made(j: string, k: string) {
  const r = Object.assign({ z: "b" as string | number }, marks);
  r[j] = r[k];
  return r;
}
function returned(): string {
  const r = made("y", "z");
  r["q" as string] = r["y" as string];
  return `${typeof r["q" as string]}${r["q" as string]}${typeof made("y", "q")["y" as string]}`;
}
// What a write or a test before an operator left of what is held is what its
// value is of, and what another operator takes.
function narrowed(i: number, five: number, k: string): string {
  const r = Object.assign({ 5: "x" as string | number }, list);
  const q = Object.assign({ z: "x" as string | number }, marks);
  r[five] = 3;
  const sum: number = (r[five] += 1);
  const kept: number = (r[five] ||= 9);
  const next = (r[five] += 2) * 2;
  let tested = 0;
  if (typeof q[k] === "number") {
    tested = (q[k] += 1) * 10 + (q[k] ??= 7);
  }
  if (typeof r[i] === "number") {
    tested += (r[i] &&= 5);
  }
  return [sum, kept, next, tested, r[five], q[k]].join("|");
}

// The value is followed to a name whose type is inferred from the call that
// the write is an argument of.
function given(j: string): string {
  const r = Object.assign({ z: "a" as string | number }, marks);
  function same<T>(value: T) {
    log.push(typeof value);
    return r;
  }
  const s = same((r[j] = 1));
  const t = same(() => (s[j] ||= 2));
  return `${s.z}${t[j]}${log.join()}`;
}
const log: string[] = [];

// A read of a value that holds its own class, within another form.
class Shelf {
  read(k: string) {
    const r = Object.assign({ z: new Shelf(), y: 1 }, marks);
    return [r[k]][0] || r[k] || [];
  }
}

function main(): string {
  return [
    sums(1, 5),
    choices("q", "z"),
    counted("q", "z"),
    converted(1, 5),
    followed("y", "z"),
    returned(),
    narrowed(1, 5, "q"),
    given("y"),
    typeof new Shelf().read("y"),
  ].join(" ");
}
