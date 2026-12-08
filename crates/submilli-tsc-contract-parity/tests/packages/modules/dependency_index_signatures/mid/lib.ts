import { make, type Values } from "@test/lib";

export function bumped(): Values<number> {
  const v = make();
  v.count = v.count + 10;
  v["extra"] = 5;
  return v;
}
