// result: 0
// A guard of an index signature by each of the object's own members (row
// `index-signature-by-values`, O-506), and one that rests on a guard a
// parameter or a field holds (row `guard-by-unknown-function`, O-436).
type Texts = Record<string, string>;
function byValues(v: unknown): v is Texts {
  return typeof v === "object" && v !== null && !Array.isArray(v) && Object.values(v).every((e) => typeof e === "string");
}
function bySome(v: unknown): v is Texts {
  return typeof v === "object" && v !== null && !Array.isArray(v) && !Object.values(v).some((e) => typeof e !== "string");
}
function byEntries(v: unknown): v is Texts {
  return typeof v === "object" && v !== null && !Array.isArray(v) && Object.entries(v).every(([k, e]) => typeof k === "string" && typeof e === "string");
}
function byPairs(v: unknown): v is Texts {
  if (typeof v !== "object" || v === null || Array.isArray(v)) return false;
  for (const pair of Object.entries(v)) {
    if (typeof pair[1] !== "string") return false;
  }
  return true;
}
function byKeys(v: unknown): v is Texts {
  if (typeof v !== "object" || v === null || Array.isArray(v)) return false;
  const o = v as Record<string, unknown>;
  for (const k of Object.keys(o)) {
    if (typeof o[k] !== "string") return false;
  }
  return true;
}
function isText(v: unknown): v is string {
  return typeof v === "string";
}
const isNumber = (v: unknown): v is number => typeof v === "number";
function byName(v: unknown): v is Texts {
  return typeof v === "object" && v !== null && !Array.isArray(v) && Object.values(v).every(isText);
}
interface Config {
  name: string;
  env: Texts;
}
function isConfig(v: unknown): v is Config {
  return (
    typeof v === "object" &&
    v !== null &&
    "name" in v &&
    typeof v.name === "string" &&
    "env" in v &&
    typeof v.env === "object" &&
    v.env !== null &&
    !Array.isArray(v.env) &&
    Object.values(v.env).every(isText)
  );
}
function arrayOf<T>(v: unknown, is: (x: unknown) => x is T): v is T[] {
  return Array.isArray(v) && v.every(is);
}
function recordOf<T>(v: unknown, is: (x: unknown) => x is T): v is Record<string, T> {
  if (typeof v !== "object" || v === null || Array.isArray(v)) return false;
  for (const e of Object.values(v)) {
    if (!is(e)) return false;
  }
  return true;
}
class Parser<T> {
  constructor(private readonly is: (x: unknown) => x is T) {}
  isList(v: unknown): v is T[] {
    return Array.isArray(v) && v.every(this.is);
  }
}
function joined(v: unknown): string {
  return byValues(v) ? Object.keys(v).map((k) => k + v[k]).join() : "no";
}
function main(): number {
  const good: unknown[] = [{ a: "x", b: "y" }, {}];
  const bad: unknown[] = [{ a: 1 }, { a: "x", b: null }, null, "s", 3, [1], ["a"]];
  const guards = [byValues, bySome, byEntries, byPairs, byKeys, byName];
  for (let i = 0; i < guards.length; i++) {
    const guard = guards[i];
    if (!good.every((v) => guard(v))) return 10 + i;
    if (bad.some((v) => guard(v))) return 20 + i;
  }
  if (joined(JSON.parse('{"a":"x","b":"y"}')) !== "ax,by" || joined(3) !== "no") return 1;
  const config: unknown = JSON.parse('{"name":"n","env":{"A":"b"}}');
  if (!isConfig(config) || config.name + config.env["A"] !== "nb") return 2;
  if (isConfig({ name: "n", env: { A: 1 } }) || isConfig({ name: "n", env: ["a"] })) return 3;
  const list: unknown = [1, 2];
  if (!arrayOf(list, isNumber) || list[0] + list[1] !== 3 || arrayOf(list, isText)) return 4;
  const counts: unknown = { a: 1, b: 2 };
  if (!recordOf(counts, isNumber) || counts["a"] + counts["b"] !== 3 || recordOf(counts, isText)) return 5;
  const parser = new Parser(isNumber);
  if (!parser.isList([1]) || parser.isList(["a"])) return 6;
  return 0;
}
