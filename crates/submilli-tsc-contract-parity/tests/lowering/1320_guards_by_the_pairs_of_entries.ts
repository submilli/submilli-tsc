// result: 3,no,3,no,3,no,3,no,3,no,3,no,c,no,pq
// Guards of a record by the pairs of `Object.entries`, each read by a use that
// cannot write it (row `index-signature-by-values`, O-506; I-1832, PRF-159).
type Texts = Record<string, string>;
function isPair(p: [string, unknown]): p is [string, string] {
  return typeof p[1] === "string";
}
function byNames(v: unknown): v is Texts {
  if (typeof v !== "object" || v === null) return false;
  for (const p of Object.entries(v)) {
    const [, e] = p;
    if (typeof e !== "string") return false;
  }
  return true;
}
function byPlace(v: unknown): v is Texts {
  if (typeof v !== "object" || v === null) return false;
  for (const p of Object.entries(v)) {
    const { 1: e } = p;
    if (typeof e !== "string") return false;
  }
  return true;
}
function byLength(v: unknown): v is Texts {
  return typeof v === "object" && v !== null && Object.entries(v).every((p) => p.length === 2 && typeof p[1] === "string");
}
function byThree(v: unknown): v is Texts {
  return typeof v === "object" && v !== null && Object.values(v).every((e, _i, _all) => typeof e === "string");
}
function byCall(v: unknown): v is Texts {
  return typeof v === "object" && v !== null && Object.entries(v).every((p) => isPair(p));
}
function byGuard(v: unknown): v is Texts {
  return typeof v === "object" && v !== null && Object.entries(v).every(isPair);
}
function ofRecords(v: unknown): v is Record<string, Texts> {
  if (typeof v !== "object" || v === null) return false;
  for (const p of Object.entries(v)) {
    const [, r] = p;
    if (typeof r !== "object" || r === null) return false;
    for (const e of Object.values(r)) {
      if (typeof e !== "string") return false;
    }
  }
  return true;
}
function isTwo(v: [unknown, unknown]): v is [string, string] {
  const [a, b] = v;
  return typeof a === "string" && typeof b === "string";
}
function main(): string {
  const right: unknown = { a: "x", b: "yz" };
  const wrong: unknown = { a: "x", b: 5 };
  const nested: unknown = { a: { b: "c" } };
  const out: string[] = [];
  for (const guard of [byNames, byPlace, byLength, byThree, byCall, byGuard]) {
    out.push(guard(right) ? String((right.a + right.b).length) : "no");
    out.push(guard(wrong) ? "wrong" : "no");
  }
  out.push(ofRecords(nested) ? nested.a.b : "no");
  out.push(ofRecords(right) ? "wrong" : "no");
  const pair: [unknown, unknown] = ["p", "q"];
  out.push(isTwo(pair) ? pair[0] + pair[1] : "no");
  return out.join(",");
}
