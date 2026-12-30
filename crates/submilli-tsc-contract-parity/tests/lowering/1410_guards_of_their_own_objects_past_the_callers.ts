// result: ssssssssssssss|nnnnnnnnnnnnnn|member 2,private 1,within 1,named 1,elements 2,made 1,class 1,let 1,filled 2,map 1,handed 3,twice 6,spread 2,mapped 2,member 2,private 1,within 1,named 1,elements 2,made 1,class 1,let 1,filled 2,map 1,handed 3,twice 6,spread 2,mapped 2
// Guards whose `catch` never runs, as what they read is an object of their own, or of their
// class's, past a function of the caller's that has it nowhere (row `guard-false-branch`; I-2907,
// PRF-301).
type V = string | number;
interface Row {
  r: string[];
}
const log: string[] = [];
class Rows {
  #rows: string[][] = [];
  private one: Row = { r: ["one"] };
  add(row: string[]): void {
    this.#rows.push(row);
  }
  isText(v: V, h: () => void): v is string {
    h();
    let n = 0;
    for (const row of this.#rows) {
      try {
        n += row.length;
      } catch {
        return false;
      }
    }
    log.push(`member ${n}`);
    return typeof v === "string";
  }
  isTextOfOne(v: V, h: () => void): v is string {
    h();
    const r = this.one.r;
    let size = 0;
    try {
      size = r.length;
    } catch {
      return false;
    }
    log.push(`private ${size}`);
    return typeof v === "string";
  }
}
const rows = new Rows();
rows.add(["a"]);
rows.add(["b"]);
function within(v: V, h: () => void): v is string {
  const o = { w: { r: ["a"] } };
  h();
  const r = o.w.r;
  let size = 0;
  try {
    size = r.length;
  } catch {
    return false;
  }
  log.push(`within ${size}`);
  return typeof v === "string";
}
function named(v: V, h: () => void): v is string {
  const o = { w: { r: ["a"] } };
  const q = o.w;
  h();
  const r = q.r;
  let size = 0;
  try {
    size = r.length;
  } catch {
    return false;
  }
  log.push(`named ${size}`);
  return typeof v === "string";
}
function elements(v: V, text: string, h: () => void): v is string {
  const parts = text.split(",").map((x) => ({ k: x, r: x.split("=") }));
  h();
  let n = 0;
  for (const part of parts) {
    const r = part.r;
    try {
      n += r.length > 0 ? 1 : 0;
    } catch {
      return false;
    }
  }
  log.push(`elements ${n}`);
  return typeof v === "string";
}
function make(): Row {
  return { r: ["made"] };
}
function made(v: V, h: () => void): v is string {
  const o = make();
  h();
  const r = o.r;
  let size = 0;
  try {
    size = r.length;
  } catch {
    return false;
  }
  log.push(`made ${size}`);
  return typeof v === "string";
}
class Page {
  r: string[] = ["page"];
}
function ofClass(v: V, h: () => void): v is string {
  const o = new Page();
  h();
  const r = o.r;
  let size = 0;
  try {
    size = r.length;
  } catch {
    return false;
  }
  log.push(`class ${size}`);
  return typeof v === "string";
}
function byLet(v: V, h: () => void): v is string {
  let o: Row = { r: [] };
  if (log.length > 0) {
    o = { r: ["let"] };
  }
  h();
  const r = o.r;
  let size = 0;
  try {
    size = r.length;
  } catch {
    return false;
  }
  log.push(`let ${size}`);
  return typeof v === "string";
}
function fill(list: string[][]): void {
  list.push(["a"], ["b"]);
}
function filled(v: V, h: () => void): v is string {
  const list: string[][] = [];
  fill(list);
  h();
  let n = 0;
  for (const row of list) {
    try {
      n += row.length;
    } catch {
      return false;
    }
  }
  log.push(`filled ${n}`);
  return typeof v === "string";
}
function byMap(v: V, h: () => void): v is string {
  const m = new Map<string, string[]>();
  m.set("a", ["a"]);
  h();
  const r = m.get("a")!;
  let size = 0;
  try {
    size = r.length;
  } catch {
    return false;
  }
  log.push(`map ${size}`);
  return typeof v === "string";
}
function each(list: number[], g: (x: number) => void): void {
  for (const x of list) g(x);
}
function eachTwice(list: number[], g: (x: number) => void): void {
  each(list, g);
  each(list, g);
}
function handed(v: V, o: Row): v is string {
  let n = 0;
  each([1, 2], (x) => {
    n += x;
  });
  const r = o.r;
  let size = 0;
  try {
    size = r.length;
  } catch {
    return false;
  }
  log.push(`handed ${size > 0 ? n : 0}`);
  return typeof v === "string";
}
function handedTwice(v: V, o: Row): v is string {
  let n = 0;
  eachTwice([1, 2], (x) => {
    n += x;
  });
  const r = o.r;
  let size = 0;
  try {
    size = r.length;
  } catch {
    return false;
  }
  log.push(`twice ${size > 0 ? n : 0}`);
  return typeof v === "string";
}
function spread(v: V, list: string[][], h: () => string[]): v is string {
  let n = 0;
  for (const row of [...list, h()]) {
    try {
      n += row.length;
    } catch {
      return false;
    }
  }
  log.push(`spread ${n}`);
  return typeof v === "string";
}
function mapped(v: V, text: string, h: (x: string) => string[]): v is string {
  const ids: string[] = [];
  ids.push(text, text);
  let n = 0;
  for (const row of ids.map(h)) {
    try {
      n += row.length;
    } catch {
      return false;
    }
  }
  log.push(`mapped ${n}`);
  return typeof v === "string";
}
let calls = 0;
const h = (): void => {
  calls += 1;
};
function tell(v: V): string {
  const o: Row = { r: ["o"] };
  return [
    rows.isText(v, h),
    rows.isTextOfOne(v, h),
    within(v, h),
    named(v, h),
    elements(v, "a=1,b=2", h),
    made(v, h),
    ofClass(v, h),
    byLet(v, h),
    filled(v, h),
    byMap(v, h),
    handed(v, o),
    handedTwice(v, o),
    spread(v, [["a"]], () => {
      h();
      return ["b"];
    }),
    mapped(v, "a", (x) => {
      h();
      return [x];
    }),
  ]
    .map((is) => (is ? "s" : "n"))
    .join("");
}
function main(): string {
  return `${tell("a")}|${tell(1)}|${log.join()}`;
}
