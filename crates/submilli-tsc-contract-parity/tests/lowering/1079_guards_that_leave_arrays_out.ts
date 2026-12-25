// result: record a+b/array 3/object/string/number/record /array 0,2,2,20,1,1,2xy,-,-,-,true,true,true
// Guards at a record of `unknown` that leave arrays out (row
// `record-guard-array`, O-208, PRF-033): the common `isRecord`, by one test
// and by returns, called by a guard of an interface, by a filter, and for its
// `false`; and a function of a default that states its result (row
// `inferred-guard-default`, O-207).
interface User { id: number; tags?: string[] }
function isRecord(v: unknown): v is Record<string, unknown> {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}
function isPlain(v: unknown): v is { [key: string]: unknown } {
  if (Array.isArray(v)) return false;
  return typeof v === "object" && v !== null;
}
function isUser(v: unknown): v is User {
  return isRecord(v) && typeof v.id === "number"
    && (v.tags === undefined || Array.isArray(v.tags) && v.tags.every((t) => typeof t === "string"));
}
function isText(x: string | undefined = "a"): boolean { return typeof x === "string"; }
function shape(v: unknown): string {
  if (isRecord(v)) return "record " + Object.keys(v).join("+");
  if (Array.isArray(v)) return "array " + String(v.length);
  return typeof v;
}
function size(v: string[] | Record<string, unknown>): number {
  return isPlain(v) ? Object.keys(v).length : v.length * 10;
}
function user(v: unknown): string { return isUser(v) ? String(v.id) + (v.tags ?? []).join("") : "-"; }
function main(): string {
  const values: unknown[] = [{ a: 1, b: 2 }, [1, 2, 3], null, "s", 4, {}, []];
  return [
    values.map((v) => shape(v)).join("/"), String(values.filter(isRecord).length), String(values.filter(isPlain).length),
    String(size(["a", "b"])), String(size({ a: 1 })),
    user({ id: 1 }), user({ id: 2, tags: ["x", "y"] }), user({ id: 3, tags: [4] }), user([1]), user(null),
    String(isText()), String(isText(undefined)), String(isText("b")),
  ].join(",");
}
