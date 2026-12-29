// result: 3,no,none,3,no,none,3,no,none,3,no,none,3,no,none,3,no,none,3,no,none|snsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsnsn
// Guards that go over an object's own members by an index over the list of its
// keys or entries, and by a pair or a pattern declared before the loop; and past
// a row read within its array by a count, a step, another index, a row of a row,
// a key that a test tells of, or in place, and what is stored and read again (rows
// `user-predicates`, `guard-false-branch`, `index-signature-by-values`; I-900,
// I-2486, I-2488, I-2489, PRF-245).
type Texts = Record<string, string>;
type Rows = string[][];
function byKeyIndex(v: object): v is Texts {
  const texts = v as Record<string, unknown>;
  const keys = Object.keys(texts);
  for (let i = 0; i < keys.length; i++) {
    const k = keys[i]!;
    if (typeof texts[k] !== "string") return false;
  }
  return true;
}
function byKeyIndexInPlace(v: object): v is Texts {
  const texts = v as Record<string, unknown>;
  const keys = Object.keys(texts);
  for (let i = keys.length - 1; i >= 0; i--) {
    const e = texts[keys[i]!];
    if (typeof e !== "string") return false;
  }
  return true;
}
function byEntryIndex(v: object): v is Texts {
  const pairs = Object.entries(v);
  for (let i = 0; i < pairs.length; i++) {
    const pair = pairs[i]!;
    if (typeof pair[1] !== "string") return false;
  }
  return true;
}
function byEntryPattern(v: object): v is Texts {
  const pairs = Object.entries(v);
  let i = pairs.length;
  while (i > 0) {
    i--;
    const [, e] = pairs[i]!;
    if (typeof e !== "string") return false;
  }
  return true;
}
function byPairBefore(v: object): v is Texts {
  let pair: [string, unknown];
  for (pair of Object.entries(v)) {
    if (typeof pair[1] !== "string") return false;
  }
  return true;
}
function byNamesBefore(v: object): v is Texts {
  let k: string;
  let e: unknown;
  for ([k, e] of Object.entries(v)) {
    if (typeof e !== "string") return false;
  }
  return true;
}
function byNewList(v: object): v is Texts {
  for (let i = 0; i < Object.values(v).length; i++) {
    const e: unknown = Object.values(v)[i];
    if (typeof e !== "string") return false;
  }
  return true;
}
function pastAPush(v: unknown, rows: Rows): v is string {
  rows.push(["p"]);
  const row = rows[0]!;
  try {
    if (row.length > 9) return typeof v === "string";
  } catch {
    return false;
  }
  return typeof v === "string";
}
function pastACount(v: unknown, rows: Rows): v is string {
  if (rows.length < 3) return typeof v === "string";
  rows.pop();
  for (const i of [0, 1]) {
    const row = rows[i]!;
    try {
      if (row.length > 9) return typeof v === "string";
    } catch {
      return false;
    }
  }
  return typeof v === "string";
}
function pastSteps(v: unknown, rows: Rows): v is string {
  let i = rows.length;
  while (i > 0) {
    i--;
    const row = rows[i]!;
    try {
      if (row.length > 9) return typeof v === "string";
    } catch {
      return false;
    }
    if (i > 0) rows.pop();
  }
  return typeof v === "string";
}
function pastPairs(v: unknown, rows: Rows): v is string {
  for (let i = 0; i !== rows.length; i++) {
    for (let j = 0; j <= i; j++) {
      const row = rows[j]!;
      try {
        if (row.length > 9) return typeof v === "string";
      } catch {
        return false;
      }
    }
  }
  return typeof v === "string";
}
function pastNamedTests(v: unknown, rows: Rows): v is string {
  const last = rows.length - 1;
  const isAny = last >= 0;
  if (!isAny) return typeof v === "string";
  const row = rows[last]!;
  try {
    if (row.length > 9) return typeof v === "string";
  } catch {
    return false;
  }
  return typeof v === "string";
}
function pastRowsOfRows(v: unknown, rows: Rows): v is string {
  const all = [rows, rows];
  for (let i = 0; i < all.length; i++) {
    for (let j = 0; j < all[i]!.length; j++) {
      const row = all[i]![j]!;
      try {
        if (row.length > 9) return typeof v === "string";
      } catch {
        return false;
      }
    }
  }
  return typeof v === "string";
}
function pastAKey(v: unknown, rows: Rows): v is string {
  const named: Record<string, string[]> = { a: ["a"] };
  if (rows.length > 1) named["b"] = ["b"];
  if (!("b" in named)) return typeof v === "string";
  const row = named["b"]!;
  try {
    if (row.length > 9) return typeof v === "string";
  } catch {
    return false;
  }
  return typeof v === "string";
}
function inPlace(v: unknown, rows: Rows): v is string {
  rows.pop();
  let n = 0;
  for (let i = rows.length - 1; i >= 0; i--) {
    try {
      if (rows[i]!.length > 9) n = 1;
    } catch {
      return false;
    }
  }
  return typeof v === "string";
}
function pastAStore(v: unknown, rows: Rows): v is string {
  const held = { row: rows[0] ?? ["none"], count: 0 };
  held.row = ["given"];
  const { row } = held;
  try {
    if (row.length > 9) return typeof v === "string";
  } catch {
    return false;
  }
  return typeof v === "string";
}
function pastATuple(v: unknown, rows: Rows): v is string {
  const pair: [string[], number] = [["t"], rows.length];
  const [row] = pair;
  try {
    if (row.length > 9) return typeof v === "string";
  } catch {
    return false;
  }
  return typeof v === "string";
}
function pastTheLast(v: unknown, rows: Rows): v is string {
  const count = rows.length;
  const last = count - 1;
  if (count === 0) return typeof v === "string";
  const row = rows[last]!;
  try {
    if (row.length > 9) return typeof v === "string";
  } catch {
    return false;
  }
  return typeof v === "string";
}
function pastAChange(v: unknown, rows: Rows): v is string {
  for (let i = 0; i + 1 < rows.length; i++) {
    [rows[i], rows[i + 1]] = [rows[i + 1]!, rows[i]!];
    const some = [0, 1].map((add) => (add > 0 ? rows[i]! : rows[i + 1]!));
    for (const row of some) {
      try {
        if (row.length > 9) return typeof v === "string";
      } catch {
        return false;
      }
    }
  }
  return typeof v === "string";
}
function main(): string {
  const right: object = { a: "x", b: "yz" };
  const wrong: object = { a: "x", b: 5 };
  const texts: string[] = [];
  for (const guard of [
    byKeyIndex,
    byKeyIndexInPlace,
    byEntryIndex,
    byEntryPattern,
    byPairBefore,
    byNamesBefore,
    byNewList,
  ]) {
    texts.push(guard(right) ? String((right.a + right.b).length) : "no");
    texts.push(guard(wrong) ? "wrong" : "no");
    texts.push(guard({}) ? "none" : "no");
  }
  const past: string[] = [];
  for (const guard of [
    pastAPush,
    pastACount,
    pastSteps,
    pastPairs,
    pastNamedTests,
    pastRowsOfRows,
    pastAKey,
    inPlace,
    pastAStore,
    pastATuple,
    pastTheLast,
    pastAChange,
  ]) {
    for (const count of [0, 1, 4]) {
      for (const one of ["s", 1] as unknown[]) {
        const rows: Rows = [];
        for (let i = 0; i < count; i++) rows.push([String(i)]);
        past.push(guard(one, rows) ? one : "n");
      }
    }
  }
  return [texts.join(","), past.join("")].join("|");
}
