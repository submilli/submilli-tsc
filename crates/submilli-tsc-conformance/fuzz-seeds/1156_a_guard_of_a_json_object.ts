// result: object a+b|array 3|null|s|4|true|object |array 0,2,2113,object a+c,t,a/b
// A guard of a JSON object that leaves arrays out (row `record-guard-array`,
// O-208 as amended by D-1019, PRF-035), called for its `true`, for its
// `false`, by a filter and by a walk of nested data; and one of a record of
// a member that it states.
type Json = string | number | boolean | null | Json[] | JsonObject;
type JsonObject = { [k: string]: Json };
type Tagged = { [k: string]: string | number; id: string };
function isObject(v: Json): v is JsonObject {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}
function isTagged(v: Tagged | string[]): v is Tagged { return !Array.isArray(v); }
function count(v: Json): number {
  if (isObject(v)) {
    let sum = 1;
    for (const key of Object.keys(v)) { sum += count(v[key] ?? null); }
    return sum;
  }
  if (Array.isArray(v)) { return v.reduce((sum: number, each) => sum + count(each), 10); }
  return v === null ? 100 : 1000;
}
function text(v: Json): string {
  if (!isObject(v)) { return Array.isArray(v) ? "array " + String(v.length) : String(v); }
  return "object " + Object.keys(v).join("+");
}
function tag(v: Tagged | string[]): string { return isTagged(v) ? v.id : v.join("/"); }
function main(): string {
  const parsed = JSON.parse("{\"a\":{\"b\":[1,null,{}]},\"c\":\"x\"}") as Json;
  const values: Json[] = [{ a: 1, b: [2] }, [1, "s", null], null, "s", 4, true, {}, []];
  return [
    values.map((v) => text(v)).join("|"), String(values.filter(isObject).length),
    String(count(parsed)), text(parsed), tag({ id: "t", n: 1 }), tag(["a", "b"]),
  ].join(",");
}
