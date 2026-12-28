// result: [1,2,"z"] 12z {"v":null}
// A made value that a cache of a nullable type holds, beside a read-only view of
// it (I-1704, PRF-117).
function main(): string {
  let cache: (number | string)[] | null = null;
  const list: readonly (number | string)[] = (cache = [1, 2].map((x) => x));
  cache.push("z");
  let again: (number | string)[] | null = null;
  const each: Iterable<number | string> = (again = [1, 2].map((x) => x));
  again.push("z");
  let text = "";
  for (const item of each) {
    text += String(item);
  }
  let box: { v: string | null } | undefined;
  const view: { readonly v: string | null } = (box = { v: "a" });
  box.v = null;
  return JSON.stringify(list) + " " + text + " " + JSON.stringify(view);
}
