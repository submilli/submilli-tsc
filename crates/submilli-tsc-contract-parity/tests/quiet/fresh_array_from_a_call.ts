// A fresh array a call gives (no array among its receiver and arguments),
// held at a wider element type and written through it: no other place holds
// it.
function main(): string {
  const wide: (string | number)[] = "a,b".split(",");
  wide.push(5);
  return String(wide.length);
}
