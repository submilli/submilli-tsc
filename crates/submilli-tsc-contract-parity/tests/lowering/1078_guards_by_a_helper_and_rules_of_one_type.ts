// result: 1,2xy,u,false,false,ap,bq,c4,-,-,true,false,E2m,-,-,true,false,true/true/false,text,false,true
// Guards that a helper shows an object to (PRF-006, D-1012), of interfaces:
// by an early return that tests an optional array, kinds tested together, a
// conditional, a named condition, an interface that extends `Error`; an error
// class of the script's that a guard throws and catches; and guards held at a
// type of no guard, in an array, in objects and by a conditional.
interface User { id: number; tags?: string[] }
type Item = { kind: "a"; x: string } | { kind: "b"; x: string } | { kind: "c"; y: number };
interface Failed extends Error { code: string }
type Rule = (v: unknown) => boolean;
class Refused extends Error {
  code: string;
  constructor(message: string, code: string) { super(message); this.code = code; }
}
function isRecord(v: unknown): v is Record<string, unknown> { return typeof v === "object" && v !== null; }
function isUser(v: unknown): v is User {
  if (!isRecord(v)) return false;
  if (v.tags !== undefined && !(Array.isArray(v.tags) && v.tags.every((t) => typeof t === "string"))) return false;
  return typeof v.id === "number";
}
function isItem(v: unknown): v is Item {
  if (!isRecord(v)) return false;
  switch (v.kind) {
    case "a":
    case "b": return typeof v.x === "string";
    case "c": return typeof v.y === "number";
    default: return false;
  }
}
function isNamed(v: unknown): v is { name: string } {
  const ok = isRecord(v) && typeof v.name === "string";
  return ok ? true : false;
}
function isFailed(v: unknown): v is Failed { return v instanceof Error && "code" in v && typeof v.code === "string"; }
function isText(v: { t: unknown }): v is { t: string } {
  if (typeof v.t !== "string") return false;
  try { throw new Refused("no", "E1"); } catch { return true; }
}
function user(v: User | string): string { return isUser(v) ? String(v.id) + (v.tags ?? []).join("") : v; }
function item(v: unknown): string { return isItem(v) ? v.kind + (v.kind === "c" ? String(v.y) : v.x) : "-"; }
function failed(v: unknown): string { return isFailed(v) ? v.code + v.message : "-"; }
const rules: Rule[] = [(v) => typeof v === "string", (v) => v === "a", (v) => v === null];
const named: { name: string; test: Rule }[] = [
  { name: "text", test: (v) => typeof v === "string" },
  { name: "a", test: (v) => v === "a" },
];
function rule(strict: boolean): Rule { const chosen: Rule = strict ? (v) => v === "a" : (v) => typeof v === "string"; return chosen; }
function main(): string {
  return [
    user({ id: 1 }), user({ id: 2, tags: ["x", "y"] }), user("u"), String(isUser({ id: 3, tags: [1] })), String(isUser(null)),
    item({ kind: "a", x: "p" }), item({ kind: "b", x: "q" }), item({ kind: "c", y: 4 }), item({ kind: "c", x: "r" }), item({ kind: "d", x: "r" }),
    String(isNamed({ name: "n" })), String(isNamed({ name: 1 })),
    failed(new Refused("m", "E2")), failed(new Error("m")), failed({ code: "E3" }), String(isText({ t: "s" })), String(isText({ t: 1 })),
    rules.map((r) => String(r("a"))).join("/"), named.filter((n) => n.test("b")).map((n) => n.name).join("/"),
    String(rule(true)("b")), String(rule(false)("b")),
  ].join(",");
}
