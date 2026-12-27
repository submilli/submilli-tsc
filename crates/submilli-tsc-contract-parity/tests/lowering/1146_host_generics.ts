// result: 0
// The type arguments of the host functions that check what they give
// against them (row `host-generics`, O-98, PRF-009): `session.get` reads
// what was stored under its type's test, at types `llm.call` has no schema
// of too, and a call with a schema reaches the host, which has no model
// here. JavaScript has neither package: the results are the runtime's.
import * as llm from "submilli:llm";
import * as session from "submilli:session";
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
enum Level { Low, High }
interface Progress { done: string[]; at: number; level: Level }
interface Tree { v: number; kids: Tree[] }
interface Severity { level: "low" | "high"; why?: string | null; at: [number, string?]; by: Record<string, { n: 1 | 2 }>; id: `id-${string}` }
function thrown(f: () => void): string {
  try {
    f();
    return "passed";
  } catch (e) {
    return e.name;
  }
}
function load<T>(key: string): T | undefined {
  return session.get<T>(key);
}
function main(): number {
  session.set("progress", { done: ["a"], at: 1, level: Level.High });
  const progress = session.get<Progress>("progress");
  check(progress !== undefined && progress.done.length === 1 && progress.level === Level.High, 1);
  session.set("tree", { v: 1, kids: [{ v: 2, kids: [] }] });
  const tree = session.get<Tree>("tree");
  check(tree !== undefined && tree.kids[0]?.v === 2, 2);
  check(session.get<Progress>("none") === undefined, 3);
  check(thrown(() => { session.get<Tree>("progress"); }) === "TypeError", 4);
  check(load<Tree>("tree")?.v === 1, 5);
  const held = session.get("tree");
  check(typeof held === "object", 6);
  const asked = thrown(() => { llm.call<Severity>("m", "p"); });
  check(asked !== "passed" && asked !== "TypeError", 7);
  const batch = thrown(() => { llm.batch<Severity[]>("m", ["p"]); });
  check(batch !== "passed" && batch !== "TypeError", 8);
  return failed;
}
