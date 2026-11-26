// throws: TypeError: no area
// A failing run through a merged interface's method (INT-025, O-73).
interface Shape {
  name: string;
}
interface Shape {
  area(): number;
}
function measure(s: Shape): number {
  return s.area();
}
function main(): number {
  return measure({
    name: "x",
    area: (): number => {
      throw new TypeError("no area");
    },
  });
}
