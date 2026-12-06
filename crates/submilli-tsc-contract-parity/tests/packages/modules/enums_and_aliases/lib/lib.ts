import { Color, Tree, Label } from "./kinds";

export { Color };
export type { Tree, Label };

export function weight(t: Tree): number {
  let sum = t.value;
  for (const kid of t.kids) {
    sum = sum + weight(kid);
  }
  return sum;
}

export function name(c: Color): Label {
  return c === Color.Red ? "red" : "other";
}
