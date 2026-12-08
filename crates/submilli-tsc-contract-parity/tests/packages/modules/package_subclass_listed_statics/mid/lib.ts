import { Base, Sub } from "@test/lib";

export function viaPackage(): string {
  Sub.count = 40;
  return `${Sub.describe()} ${Sub.plain()} ${Sub.count} ${Base.count} ${Sub.named()}`;
}
