// result: 0
// A `?.` of a read that may find no value, which TypeScript types as
// never nullish (row `missing-value`, INT-140, D-775): for an array, a
// tuple by a key past its elements, a string, a `Record` (by key and by
// name) and a match group, at each check the row lists and into each
// place whose type names `undefined`, missing and present. Where the
// read finds no value the chain is `undefined` there, as in JavaScript.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
interface P {
  x: number;
}
function opt(n?: number): string {
  return n === undefined ? "u" : String(n);
}
function orU(n: number | undefined): string {
  return n === undefined ? "u" : String(n);
}
const xs: P[] = [{ x: 1 }];
const t: [P, P] = [{ x: 1 }, { x: 2 }];
// (PRF-021, D-935) generic-limits: the tuple is read by a key that is no
// numeric literal through its value held at a readonly array (O-34 rejects
// such a key of a tuple); by a literal, still the tuple.
const tv: readonly P[] = t;
const s = "ab";
const r: Record<string, P> = { a: { x: 3 } };
const m = /(a)(x)?/.exec("ab")!;
let i = 5;
let k = "zz";
function result0(missing: boolean): number | undefined {
  return missing ? xs[i]?.x : xs[0]?.x;
}
function result1(missing: boolean): number | undefined {
  return missing ? tv[i]?.x : t[1]?.x;
}
function result2(missing: boolean): number | undefined {
  return missing ? s[i]?.length : s[0]?.length;
}
function result3(missing: boolean): number | undefined {
  return missing ? r[k]?.x : r.a?.x;
}
function result4(missing: boolean): number | undefined {
  return missing ? r.zz?.x : r["a"]?.x;
}
function result5(missing: boolean): number | undefined {
  return missing ? m[2]?.length : m[1]?.length;
}
function main(): number {
  // array
  check(xs[i]?.x === undefined && xs[0]?.x !== undefined, "array: === and !==");
  check((xs[i]?.x ?? -1) === -1 && (xs[0]?.x ?? -1) === 1, "array: ??");
  check((xs[i]?.x || -1) === -1 && (xs[0]?.x || -1) === 1, "array: ||");
  check(!xs[i]?.x && !!xs[0]?.x, "array: !");
  check(typeof xs[i]?.x === "undefined" && typeof xs[0]?.x === "number", "array: typeof");
  let if0 = 0;
  if (xs[i]?.x) {
    if0 += 1;
  }
  if (xs[0]?.x) {
    if0 += 2;
  }
  check(if0 === 2, "array: if");
  check((xs[i]?.x ? 1 : 2) === 2 && (xs[0]?.x ? 1 : 2) === 1, "array: ?:");
  let loops0 = 0;
  while (xs[i]?.x) {
    loops0 += 10;
    break;
  }
  for (; xs[i]?.x; ) {
    loops0 += 100;
    break;
  }
  do {
    loops0 += 1;
  } while (xs[i]?.x);
  while (xs[0]?.x) {
    loops0 += 1000;
    break;
  }
  check(loops0 === 1001, "array: while, for, do");
  let tests0 = 0;
  if (xs[i]?.x && xs[i]?.x > 0) {
    tests0 += 1;
  }
  if (xs[i]?.x || xs[0]?.x) {
    tests0 += 2;
  }
  check(tests0 === 2, "array: && and || in a test");
  let switched0 = "";
  switch (xs[i]?.x) {
    case 1:
      switched0 = "case";
      break;
    default:
      switched0 = "default";
  }
  check(switched0 === "default", "array: switch");
  check(result0(true) === undefined && result0(false) === 1, "array: a written result");
  check(opt(xs[i]?.x) === "u" && opt(xs[0]?.x) === "1", "array: an optional parameter");
  check(orU(xs[i]?.x) === "u" && orU(xs[0]?.x) === "1", "array: a parameter with undefined");
  const literal0: { v?: number; w: number | undefined } = { v: xs[i]?.x, w: xs[0]?.x };
  check(literal0.v === undefined && literal0.w === 1, "array: a literal's members");
  const elements0: (number | undefined)[] = [xs[i]?.x, xs[0]?.x];
  check(elements0[0] === undefined && elements0[1] === 1, "array: an array literal's elements");
  const annotated0: number | undefined = xs[i]?.x;
  check(annotated0 === undefined, "array: an annotated local");
  let assigned0: number | undefined = 0;
  assigned0 = xs[i]?.x;
  check(assigned0 === undefined, "array: an assignment to a local");
  check((xs[i]?.x as number | undefined) === undefined, "array: a cast");
  const held0 = xs[i]?.x;
  const present0 = xs[0]?.x;
  check(held0 === undefined && present0 === 1, "array: a local that holds it");
  check(xs[0]?.x + 1 === 1 + 1, "array: present, elsewhere");
  // tuple
  check(tv[i]?.x === undefined && t[1]?.x !== undefined, "tuple: === and !==");
  check((tv[i]?.x ?? -1) === -1 && (t[1]?.x ?? -1) === 2, "tuple: ??");
  check((tv[i]?.x || -1) === -1 && (t[1]?.x || -1) === 2, "tuple: ||");
  check(!tv[i]?.x && !!t[1]?.x, "tuple: !");
  check(typeof tv[i]?.x === "undefined" && typeof t[1]?.x === "number", "tuple: typeof");
  let if1 = 0;
  if (tv[i]?.x) {
    if1 += 1;
  }
  if (t[1]?.x) {
    if1 += 2;
  }
  check(if1 === 2, "tuple: if");
  check((tv[i]?.x ? 1 : 2) === 2 && (t[1]?.x ? 1 : 2) === 1, "tuple: ?:");
  let loops1 = 0;
  while (tv[i]?.x) {
    loops1 += 10;
    break;
  }
  for (; tv[i]?.x; ) {
    loops1 += 100;
    break;
  }
  do {
    loops1 += 1;
  } while (tv[i]?.x);
  while (t[1]?.x) {
    loops1 += 1000;
    break;
  }
  check(loops1 === 1001, "tuple: while, for, do");
  let tests1 = 0;
  if (tv[i]?.x && tv[i]?.x > 0) {
    tests1 += 1;
  }
  if (tv[i]?.x || t[1]?.x) {
    tests1 += 2;
  }
  check(tests1 === 2, "tuple: && and || in a test");
  let switched1 = "";
  switch (tv[i]?.x) {
    case 2:
      switched1 = "case";
      break;
    default:
      switched1 = "default";
  }
  check(switched1 === "default", "tuple: switch");
  check(result1(true) === undefined && result1(false) === 2, "tuple: a written result");
  check(opt(tv[i]?.x) === "u" && opt(t[1]?.x) === "2", "tuple: an optional parameter");
  check(orU(tv[i]?.x) === "u" && orU(t[1]?.x) === "2", "tuple: a parameter with undefined");
  const literal1: { v?: number; w: number | undefined } = { v: tv[i]?.x, w: t[1]?.x };
  check(literal1.v === undefined && literal1.w === 2, "tuple: a literal's members");
  const elements1: (number | undefined)[] = [tv[i]?.x, t[1]?.x];
  check(elements1[0] === undefined && elements1[1] === 2, "tuple: an array literal's elements");
  const annotated1: number | undefined = tv[i]?.x;
  check(annotated1 === undefined, "tuple: an annotated local");
  let assigned1: number | undefined = 0;
  assigned1 = tv[i]?.x;
  check(assigned1 === undefined, "tuple: an assignment to a local");
  check((tv[i]?.x as number | undefined) === undefined, "tuple: a cast");
  const held1 = tv[i]?.x;
  const present1 = t[1]?.x;
  check(held1 === undefined && present1 === 2, "tuple: a local that holds it");
  check(t[1]?.x + 1 === 2 + 1, "tuple: present, elsewhere");
  // string
  check(s[i]?.length === undefined && s[0]?.length !== undefined, "string: === and !==");
  check((s[i]?.length ?? -1) === -1 && (s[0]?.length ?? -1) === 1, "string: ??");
  check((s[i]?.length || -1) === -1 && (s[0]?.length || -1) === 1, "string: ||");
  check(!s[i]?.length && !!s[0]?.length, "string: !");
  check(typeof s[i]?.length === "undefined" && typeof s[0]?.length === "number", "string: typeof");
  let if2 = 0;
  if (s[i]?.length) {
    if2 += 1;
  }
  if (s[0]?.length) {
    if2 += 2;
  }
  check(if2 === 2, "string: if");
  check((s[i]?.length ? 1 : 2) === 2 && (s[0]?.length ? 1 : 2) === 1, "string: ?:");
  let loops2 = 0;
  while (s[i]?.length) {
    loops2 += 10;
    break;
  }
  for (; s[i]?.length; ) {
    loops2 += 100;
    break;
  }
  do {
    loops2 += 1;
  } while (s[i]?.length);
  while (s[0]?.length) {
    loops2 += 1000;
    break;
  }
  check(loops2 === 1001, "string: while, for, do");
  let tests2 = 0;
  if (s[i]?.length && s[i]?.length > 0) {
    tests2 += 1;
  }
  if (s[i]?.length || s[0]?.length) {
    tests2 += 2;
  }
  check(tests2 === 2, "string: && and || in a test");
  let switched2 = "";
  switch (s[i]?.length) {
    case 1:
      switched2 = "case";
      break;
    default:
      switched2 = "default";
  }
  check(switched2 === "default", "string: switch");
  check(result2(true) === undefined && result2(false) === 1, "string: a written result");
  check(opt(s[i]?.length) === "u" && opt(s[0]?.length) === "1", "string: an optional parameter");
  check(orU(s[i]?.length) === "u" && orU(s[0]?.length) === "1", "string: a parameter with undefined");
  const literal2: { v?: number; w: number | undefined } = { v: s[i]?.length, w: s[0]?.length };
  check(literal2.v === undefined && literal2.w === 1, "string: a literal's members");
  const elements2: (number | undefined)[] = [s[i]?.length, s[0]?.length];
  check(elements2[0] === undefined && elements2[1] === 1, "string: an array literal's elements");
  const annotated2: number | undefined = s[i]?.length;
  check(annotated2 === undefined, "string: an annotated local");
  let assigned2: number | undefined = 0;
  assigned2 = s[i]?.length;
  check(assigned2 === undefined, "string: an assignment to a local");
  check((s[i]?.length as number | undefined) === undefined, "string: a cast");
  const held2 = s[i]?.length;
  const present2 = s[0]?.length;
  check(held2 === undefined && present2 === 1, "string: a local that holds it");
  check(s[0]?.length + 1 === 1 + 1, "string: present, elsewhere");
  // record
  check(r[k]?.x === undefined && r.a?.x !== undefined, "record: === and !==");
  check((r[k]?.x ?? -1) === -1 && (r.a?.x ?? -1) === 3, "record: ??");
  check((r[k]?.x || -1) === -1 && (r.a?.x || -1) === 3, "record: ||");
  check(!r[k]?.x && !!r.a?.x, "record: !");
  check(typeof r[k]?.x === "undefined" && typeof r.a?.x === "number", "record: typeof");
  let if3 = 0;
  if (r[k]?.x) {
    if3 += 1;
  }
  if (r.a?.x) {
    if3 += 2;
  }
  check(if3 === 2, "record: if");
  check((r[k]?.x ? 1 : 2) === 2 && (r.a?.x ? 1 : 2) === 1, "record: ?:");
  let loops3 = 0;
  while (r[k]?.x) {
    loops3 += 10;
    break;
  }
  for (; r[k]?.x; ) {
    loops3 += 100;
    break;
  }
  do {
    loops3 += 1;
  } while (r[k]?.x);
  while (r.a?.x) {
    loops3 += 1000;
    break;
  }
  check(loops3 === 1001, "record: while, for, do");
  let tests3 = 0;
  if (r[k]?.x && r[k]?.x > 0) {
    tests3 += 1;
  }
  if (r[k]?.x || r.a?.x) {
    tests3 += 2;
  }
  check(tests3 === 2, "record: && and || in a test");
  let switched3 = "";
  switch (r[k]?.x) {
    case 3:
      switched3 = "case";
      break;
    default:
      switched3 = "default";
  }
  check(switched3 === "default", "record: switch");
  check(result3(true) === undefined && result3(false) === 3, "record: a written result");
  check(opt(r[k]?.x) === "u" && opt(r.a?.x) === "3", "record: an optional parameter");
  check(orU(r[k]?.x) === "u" && orU(r.a?.x) === "3", "record: a parameter with undefined");
  const literal3: { v?: number; w: number | undefined } = { v: r[k]?.x, w: r.a?.x };
  check(literal3.v === undefined && literal3.w === 3, "record: a literal's members");
  const elements3: (number | undefined)[] = [r[k]?.x, r.a?.x];
  check(elements3[0] === undefined && elements3[1] === 3, "record: an array literal's elements");
  const annotated3: number | undefined = r[k]?.x;
  check(annotated3 === undefined, "record: an annotated local");
  let assigned3: number | undefined = 0;
  assigned3 = r[k]?.x;
  check(assigned3 === undefined, "record: an assignment to a local");
  check((r[k]?.x as number | undefined) === undefined, "record: a cast");
  const held3 = r[k]?.x;
  const present3 = r.a?.x;
  check(held3 === undefined && present3 === 3, "record: a local that holds it");
  check(r.a?.x + 1 === 3 + 1, "record: present, elsewhere");
  // record by name
  check(r.zz?.x === undefined && r["a"]?.x !== undefined, "record by name: === and !==");
  check((r.zz?.x ?? -1) === -1 && (r["a"]?.x ?? -1) === 3, "record by name: ??");
  check((r.zz?.x || -1) === -1 && (r["a"]?.x || -1) === 3, "record by name: ||");
  check(!r.zz?.x && !!r["a"]?.x, "record by name: !");
  check(typeof r.zz?.x === "undefined" && typeof r["a"]?.x === "number", "record by name: typeof");
  let if4 = 0;
  if (r.zz?.x) {
    if4 += 1;
  }
  if (r["a"]?.x) {
    if4 += 2;
  }
  check(if4 === 2, "record by name: if");
  check((r.zz?.x ? 1 : 2) === 2 && (r["a"]?.x ? 1 : 2) === 1, "record by name: ?:");
  let loops4 = 0;
  while (r.zz?.x) {
    loops4 += 10;
    break;
  }
  for (; r.zz?.x; ) {
    loops4 += 100;
    break;
  }
  do {
    loops4 += 1;
  } while (r.zz?.x);
  while (r["a"]?.x) {
    loops4 += 1000;
    break;
  }
  check(loops4 === 1001, "record by name: while, for, do");
  let tests4 = 0;
  if (r.zz?.x && r.zz?.x > 0) {
    tests4 += 1;
  }
  if (r.zz?.x || r["a"]?.x) {
    tests4 += 2;
  }
  check(tests4 === 2, "record by name: && and || in a test");
  let switched4 = "";
  switch (r.zz?.x) {
    case 3:
      switched4 = "case";
      break;
    default:
      switched4 = "default";
  }
  check(switched4 === "default", "record by name: switch");
  check(result4(true) === undefined && result4(false) === 3, "record by name: a written result");
  check(opt(r.zz?.x) === "u" && opt(r["a"]?.x) === "3", "record by name: an optional parameter");
  check(orU(r.zz?.x) === "u" && orU(r["a"]?.x) === "3", "record by name: a parameter with undefined");
  const literal4: { v?: number; w: number | undefined } = { v: r.zz?.x, w: r["a"]?.x };
  check(literal4.v === undefined && literal4.w === 3, "record by name: a literal's members");
  const elements4: (number | undefined)[] = [r.zz?.x, r["a"]?.x];
  check(elements4[0] === undefined && elements4[1] === 3, "record by name: an array literal's elements");
  const annotated4: number | undefined = r.zz?.x;
  check(annotated4 === undefined, "record by name: an annotated local");
  let assigned4: number | undefined = 0;
  assigned4 = r.zz?.x;
  check(assigned4 === undefined, "record by name: an assignment to a local");
  check((r.zz?.x as number | undefined) === undefined, "record by name: a cast");
  const held4 = r.zz?.x;
  const present4 = r["a"]?.x;
  check(held4 === undefined && present4 === 3, "record by name: a local that holds it");
  check(r["a"]?.x + 1 === 3 + 1, "record by name: present, elsewhere");
  // group
  check(m[2]?.length === undefined && m[1]?.length !== undefined, "group: === and !==");
  check((m[2]?.length ?? -1) === -1 && (m[1]?.length ?? -1) === 1, "group: ??");
  check((m[2]?.length || -1) === -1 && (m[1]?.length || -1) === 1, "group: ||");
  check(!m[2]?.length && !!m[1]?.length, "group: !");
  check(typeof m[2]?.length === "undefined" && typeof m[1]?.length === "number", "group: typeof");
  let if5 = 0;
  if (m[2]?.length) {
    if5 += 1;
  }
  if (m[1]?.length) {
    if5 += 2;
  }
  check(if5 === 2, "group: if");
  check((m[2]?.length ? 1 : 2) === 2 && (m[1]?.length ? 1 : 2) === 1, "group: ?:");
  let loops5 = 0;
  while (m[2]?.length) {
    loops5 += 10;
    break;
  }
  for (; m[2]?.length; ) {
    loops5 += 100;
    break;
  }
  do {
    loops5 += 1;
  } while (m[2]?.length);
  while (m[1]?.length) {
    loops5 += 1000;
    break;
  }
  check(loops5 === 1001, "group: while, for, do");
  let tests5 = 0;
  if (m[2]?.length && m[2]?.length > 0) {
    tests5 += 1;
  }
  if (m[2]?.length || m[1]?.length) {
    tests5 += 2;
  }
  check(tests5 === 2, "group: && and || in a test");
  let switched5 = "";
  switch (m[2]?.length) {
    case 1:
      switched5 = "case";
      break;
    default:
      switched5 = "default";
  }
  check(switched5 === "default", "group: switch");
  check(result5(true) === undefined && result5(false) === 1, "group: a written result");
  check(opt(m[2]?.length) === "u" && opt(m[1]?.length) === "1", "group: an optional parameter");
  check(orU(m[2]?.length) === "u" && orU(m[1]?.length) === "1", "group: a parameter with undefined");
  const literal5: { v?: number; w: number | undefined } = { v: m[2]?.length, w: m[1]?.length };
  check(literal5.v === undefined && literal5.w === 1, "group: a literal's members");
  const elements5: (number | undefined)[] = [m[2]?.length, m[1]?.length];
  check(elements5[0] === undefined && elements5[1] === 1, "group: an array literal's elements");
  const annotated5: number | undefined = m[2]?.length;
  check(annotated5 === undefined, "group: an annotated local");
  let assigned5: number | undefined = 0;
  assigned5 = m[2]?.length;
  check(assigned5 === undefined, "group: an assignment to a local");
  check((m[2]?.length as number | undefined) === undefined, "group: a cast");
  const held5 = m[2]?.length;
  const present5 = m[1]?.length;
  check(held5 === undefined && present5 === 1, "group: a local that holds it");
  check(m[1]?.length + 1 === 1 + 1, "group: present, elsewhere");
  i = 0;
  k = "a";
  check(xs[i]?.x === 1 && tv[i]?.x === 1 && s[i]?.length === 1 && r[k]?.x === 3, "present by variable");
  return failures;
}
