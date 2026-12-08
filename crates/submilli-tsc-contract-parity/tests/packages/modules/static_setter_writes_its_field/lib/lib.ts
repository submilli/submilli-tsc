export class Settings {
  static level: number = 1;

  static set named(v: string) {
    Settings.level = v.length;
  }
}
