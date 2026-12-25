// result: none,c2,c2,closed,m,h,n6,s2,ok,s2,ok,n6,s2,none,s2,number,string,none,A,B,C,empty,blank ,x,no,no,none,none,n,none
// Conditions whose value may be their left operand's: of a `??=` and a `||=`
// (row `coalesce-assignment-narrowing`, O-205, PRF-033), in a branch, held by
// a `const`, in a `case`; and of an `a && b` whose member a chain reads (row
// `optional-chain-condition-narrowing`, O-206), each read tested by itself;
// and the narrowing that stays: of an object's `??=`, of the assigned name.
interface Conn { id: string }
class Pool {
  conn: Conn | null = null;
  made: number = 0;
  open(ok: boolean): Conn | null { this.made += 1; return ok ? { id: "c" + String(this.made) } : null; }
  id(ok: boolean): string {
    const conn = (this.conn ??= this.open(ok));
    if (!conn) { return "none"; }
    return conn.id;
  }
}
function connect(held: Conn | null, made: Conn | null): string {
  let conn = held;
  if (!(conn ??= made)) { return "closed"; }
  return conn.id;
}
function branch(x: string | number, ok: boolean | undefined): string {
  let k = ok;
  if (!(k ??= typeof x === "number")) { return typeof x === "string" ? "s" + String(x.length) : "n" + String(x + 1); }
  return "ok";
}
function held(x: string | number, done: boolean): string {
  let ok = done;
  const r = (ok ||= typeof x === "string");
  if (r) { return typeof x === "string" ? "s" + String(x.length) : "n" + String(x + 1); }
  return "none";
}
function cased(x: string | number, done: boolean): string {
  let ok = done;
  switch (true) {
    case (ok ||= typeof x === "string"): return typeof x;
    default: return "none";
  }
}
function name(s: string | null, d: string): string { let v = s; if (v ||= d) { return v.toUpperCase(); } return "empty"; }
function chain(q: "x" | "" | undefined, z: string | undefined): string {
  if ((q && z)?.includes("")) { return q === "x" ? "x" : "blank " + String(q); }
  return "no";
}
function mail(u: { name: string; email?: string } | null): string {
  if ((u && u.email)?.includes("@")) { return u.name; }
  return "none";
}
function main(): string {
  const pool = new Pool();
  return [
    pool.id(false), pool.id(true), pool.id(false),
    connect(null, null), connect(null, { id: "m" }), connect({ id: "h" }, null),
    branch(5, false), branch("ab", false), branch(5, undefined), branch("ab", undefined), branch(5, true),
    held(5, true), held("ab", true), held(5, false), held("ab", false),
    cased(5, true), cased("a", false), cased(5, false),
    name(null, "a"), name("", "b"), name("c", "d"), name("", ""),
    chain("", "z"), chain("x", "z"), chain("x", undefined), chain(undefined, "z"),
    mail(null), mail({ name: "n" }), mail({ name: "n", email: "a@b" }), mail({ name: "n", email: "" }),
  ].join(",");
}
