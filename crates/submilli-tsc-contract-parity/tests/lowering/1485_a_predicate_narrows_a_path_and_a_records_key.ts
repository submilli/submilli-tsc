// result: ada|0|7|none|4|ok|2|5,3|2:x|6|3|5
// A call of a predicate or an assertion of the program narrows a property
// path and a record's key as TypeScript narrows them (row
// `stable-predicate-reference`, O-37 as amended, PRF-411): the read past it
// is a checked read of the property, and the value is JavaScript's.
type Json = Record<string, unknown>;
type Box = { v: string | number | null; list?: unknown; next?: Box };
function isObj(x: unknown): x is Json {
  return typeof x === "object" && x !== null && !Array.isArray(x);
}
function isNum(x: unknown): x is number {
  return typeof x === "number";
}
function assert(c: boolean): asserts c {
  if (!c) {
    throw new Error("assertion");
  }
}
function isText(x: string | number | null): x is string {
  return typeof x === "string";
}
function present(x: string | number | null): asserts x is string | number {
  assert(x !== null);
}
class Cell {
  v: string | number = 4;
  isNum(): this is { v: number } {
    return typeof this.v === "number";
  }
}
function name(j: Json): unknown {
  if (isObj(j["data"])) {
    return j["data"]["name"];
  }
  return "no data";
}
function count(r: Json): number {
  const c = isObj(r["c"]) ? (r["c"] as Record<string, unknown>) : {};
  return Object.keys(c).length;
}
function deep(r: Json): string {
  const inner = isObj(r["a"]) && isObj(r["a"]["b"]) ? r["a"]["b"]["c"] : "none";
  return String(inner);
}
function length(o: Box): number {
  assert(o.v !== null);
  assert(typeof o.v === "string");
  return o.v.length;
}
function condition(o: { readonly v: string | number | null }): string {
  const ok = isText(o.v);
  return ok ? o.v.toLowerCase() : "no";
}
function past(o: Box): string | number {
  present(o.v);
  const v: string | number = o.v;
  return v;
}
function loop(o: Box): string {
  const seen: number[] = [];
  while (o.v !== null && isNum(o.v) && o.v > 2) {
    seen.push(o.v);
    o.v = o.v - 2;
  }
  return seen.join();
}
function early(o: Box): string {
  if (!o.next || o.next.v === null || !isText(o.next.v)) {
    return "no";
  }
  return o.next.v.length + ":" + o.next.v.slice(1);
}
function pattern(o: Box): number {
  if (o.v !== null && isNum(o.v)) {
    const { v } = o;
    return v + 1;
  }
  return 0;
}
function write(o: Box): string {
  if (o.v !== null && isNum(o.v)) {
    o.v++;
    o.v += 1;
    return String(o.v);
  }
  return "no";
}
function main(): string {
  const j = JSON.parse('{"data": {"name": "ada"}, "a": {"b": {"c": 7}}}') as Json;
  const cell = new Cell();
  return [
    name(j),
    count(j),
    deep(j),
    deep({ a: 1 }),
    length({ v: "four" }),
    condition({ v: "OK" }),
    past({ v: 2 }),
    loop({ v: 5 }),
    early({ v: null, next: { v: "xx" } }),
    pattern({ v: 5 }),
    write({ v: 1 }),
    cell.isNum() ? cell.v + 1 : "c",
  ].join("|");
}
