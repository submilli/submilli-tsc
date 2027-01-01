// result: 1,2,3|n4 t7|10,20|a>b>end|3
// A `const` in a loop that is a conditional of calls, each given the cursor
// that the loop assigns from it (row `loop-call-circularity`, O-1150; PRF-481):
// TypeScript reports TS7022, and its value is the called function's.
interface Page {
  items: number[];
  next: string | null;
}
interface Total {
  total: number;
  next: string | null;
}
function after(cursor: string | null): string | null {
  return cursor === null ? "a" : cursor === "a" ? "b" : null;
}
function count(cursor: string | null): number {
  return cursor === null ? 1 : cursor === "a" ? 2 : 3;
}
function small(cursor: string | null): Page {
  return { items: [count(cursor)], next: after(cursor) };
}
function big(cursor: string | null): Page {
  return { items: [count(cursor) * 10], next: cursor === null ? "a" : null };
}
function total(cursor: string | null): Total {
  return { total: 7, next: null };
}
function listed(options: { limit: number; cursor?: string }): Page {
  return small(options.cursor ?? null);
}
function all(isBig: boolean): string {
  const items: number[] = [];
  let cursor: string | null = null;
  while (true) {
    const page = isBig ? big(cursor) : small(cursor);
    items.push(...page.items);
    if (page.next === null) {
      break;
    }
    cursor = page.next;
  }
  return items.join(",");
}
function either(): string {
  const seen: string[] = [];
  let cursor: string | null = null;
  for (let turn = 0; turn < 2; turn++) {
    const page = turn === 0 ? small(cursor) : total(cursor);
    seen.push("total" in page ? `t${page.total}` : `n${page.items.length + 3}`);
    cursor = page.next;
  }
  return seen.join(" ");
}
function named(): string {
  let path = "";
  let cursor: string | undefined;
  do {
    const page = cursor === undefined ? listed({ limit: 1 }) : listed({ limit: 1, cursor });
    const next = page.next ?? undefined;
    path += next === undefined ? "end" : `${next}>`;
    cursor = next;
  } while (cursor !== undefined);
  return path;
}
function options(): number {
  let turns = 0;
  let cursor: string | null = null;
  while (true) {
    const given = cursor === null ? { limit: 1 } : { limit: 1, cursor };
    const page = turns > 5 ? listed({ limit: 2 }) : listed(given);
    turns += 1;
    if (page.next === null) {
      return turns;
    }
    cursor = page.next;
  }
}
function main(): string {
  return [all(false), either(), all(true), named(), String(options())].join("|");
}
