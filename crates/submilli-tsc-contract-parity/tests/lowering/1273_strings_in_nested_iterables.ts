// result: "ab"
// A string at an `Iterable<string>` nested in the type of a value read from a
// record (INT-186). The back end's test of the nested type asks the generic
// form of `Iterable`, which a string is no value of (I-1705).
function main(): string {
  const byKey: Record<string, Iterable<string>[]> = { a: ["ab"] };
  let out = "";
  for (const key of Object.keys(byKey)) {
    for (const xs of byKey[key]) {
      for (const x of xs) {
        out += x;
      }
    }
  }
  return out;
}
