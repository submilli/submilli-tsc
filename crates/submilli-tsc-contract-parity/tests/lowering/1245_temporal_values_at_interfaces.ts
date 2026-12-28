// result: 0
// A `Temporal` value at an interface of the script, one whose methods give
// other `Temporal` types too, and an interface that extends a `Temporal` type
// at its base (INT-132 (a), I-633).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface LikeDuration {
  readonly days: number;
  toString(): string;
}
interface MineDuration extends Temporal.Duration {
  readonly tag?: string;
}
function likeDuration(value: LikeDuration): number {
  return value.days;
}
function baseDuration(value: Temporal.Duration): number {
  return value.days;
}
function mineDuration(value: MineDuration): number {
  return baseDuration(value) + (value.tag === undefined ? 0 : 1);
}
class TaggedDuration extends Temporal.Duration {
  readonly tag: string = "t";
}
interface LikeInstant {
  readonly epochMilliseconds: number;
  toString(): string;
}
interface MineInstant extends Temporal.Instant {
  readonly tag?: string;
}
function likeInstant(value: LikeInstant): number {
  return value.epochMilliseconds;
}
function baseInstant(value: Temporal.Instant): number {
  return value.epochMilliseconds;
}
function mineInstant(value: MineInstant): number {
  return baseInstant(value) + (value.tag === undefined ? 0 : 1);
}
class TaggedInstant extends Temporal.Instant {
  readonly tag: string = "t";
}
interface LikePlainDate {
  readonly day: number;
  toString(): string;
}
interface MinePlainDate extends Temporal.PlainDate {
  readonly tag?: string;
}
function likePlainDate(value: LikePlainDate): number {
  return value.day;
}
function basePlainDate(value: Temporal.PlainDate): number {
  return value.day;
}
function minePlainDate(value: MinePlainDate): number {
  return basePlainDate(value) + (value.tag === undefined ? 0 : 1);
}
class TaggedPlainDate extends Temporal.PlainDate {
  readonly tag: string = "t";
}
interface LikePlainDateTime {
  readonly hour: number;
  toString(): string;
}
interface MinePlainDateTime extends Temporal.PlainDateTime {
  readonly tag?: string;
}
function likePlainDateTime(value: LikePlainDateTime): number {
  return value.hour;
}
function basePlainDateTime(value: Temporal.PlainDateTime): number {
  return value.hour;
}
function minePlainDateTime(value: MinePlainDateTime): number {
  return basePlainDateTime(value) + (value.tag === undefined ? 0 : 1);
}
class TaggedPlainDateTime extends Temporal.PlainDateTime {
  readonly tag: string = "t";
}
interface LikePlainMonthDay {
  readonly day: number;
  toString(): string;
}
interface MinePlainMonthDay extends Temporal.PlainMonthDay {
  readonly tag?: string;
}
function likePlainMonthDay(value: LikePlainMonthDay): number {
  return value.day;
}
function basePlainMonthDay(value: Temporal.PlainMonthDay): number {
  return value.day;
}
function minePlainMonthDay(value: MinePlainMonthDay): number {
  return basePlainMonthDay(value) + (value.tag === undefined ? 0 : 1);
}
class TaggedPlainMonthDay extends Temporal.PlainMonthDay {
  readonly tag: string = "t";
}
interface LikePlainTime {
  readonly minute: number;
  toString(): string;
}
interface MinePlainTime extends Temporal.PlainTime {
  readonly tag?: string;
}
function likePlainTime(value: LikePlainTime): number {
  return value.minute;
}
function basePlainTime(value: Temporal.PlainTime): number {
  return value.minute;
}
function minePlainTime(value: MinePlainTime): number {
  return basePlainTime(value) + (value.tag === undefined ? 0 : 1);
}
class TaggedPlainTime extends Temporal.PlainTime {
  readonly tag: string = "t";
}
interface LikePlainYearMonth {
  readonly month: number;
  toString(): string;
}
interface MinePlainYearMonth extends Temporal.PlainYearMonth {
  readonly tag?: string;
}
function likePlainYearMonth(value: LikePlainYearMonth): number {
  return value.month;
}
function basePlainYearMonth(value: Temporal.PlainYearMonth): number {
  return value.month;
}
function minePlainYearMonth(value: MinePlainYearMonth): number {
  return basePlainYearMonth(value) + (value.tag === undefined ? 0 : 1);
}
class TaggedPlainYearMonth extends Temporal.PlainYearMonth {
  readonly tag: string = "t";
}
interface LikeZonedDateTime {
  readonly epochMilliseconds: number;
  toString(): string;
}
interface MineZonedDateTime extends Temporal.ZonedDateTime {
  readonly tag?: string;
}
function likeZonedDateTime(value: LikeZonedDateTime): number {
  return value.epochMilliseconds;
}
function baseZonedDateTime(value: Temporal.ZonedDateTime): number {
  return value.epochMilliseconds;
}
function mineZonedDateTime(value: MineZonedDateTime): number {
  return baseZonedDateTime(value) + (value.tag === undefined ? 0 : 1);
}
class TaggedZonedDateTime extends Temporal.ZonedDateTime {
  readonly tag: string = "t";
}
interface Dated {
  readonly year: number;
  add(duration: string): Temporal.PlainDate;
  until(other: string): Temporal.Duration;
}
function later(value: Dated): number {
  return value.add("P1Y").year + value.until("2020-01-05").days;
}
function main(): number {
  const valueDuration = new Temporal.Duration(0, 0, 0, 1, 2);
  check(likeDuration(valueDuration) === 1, 1);
  const heldDuration: LikeDuration[] = [valueDuration];
  check(heldDuration[0].days === 1 && heldDuration[0].toString() === "P1DT2H", 2);
  check(mineDuration(new TaggedDuration(0, 0, 0, 1, 2)) === 1 + 1, 3);
  const valueInstant = new Temporal.Instant(1000000n);
  check(likeInstant(valueInstant) === 1, 4);
  const heldInstant: LikeInstant[] = [valueInstant];
  check(heldInstant[0].epochMilliseconds === 1 && heldInstant[0].toString() === "1970-01-01T00:00:00.001Z", 5);
  check(mineInstant(new TaggedInstant(1000000n)) === 1 + 1, 6);
  const valuePlainDate = new Temporal.PlainDate(2020, 1, 2);
  check(likePlainDate(valuePlainDate) === 2, 7);
  const heldPlainDate: LikePlainDate[] = [valuePlainDate];
  check(heldPlainDate[0].day === 2 && heldPlainDate[0].toString() === "2020-01-02", 8);
  check(minePlainDate(new TaggedPlainDate(2020, 1, 2)) === 2 + 1, 9);
  const valuePlainDateTime = new Temporal.PlainDateTime(2020, 1, 2, 3);
  check(likePlainDateTime(valuePlainDateTime) === 3, 10);
  const heldPlainDateTime: LikePlainDateTime[] = [valuePlainDateTime];
  check(heldPlainDateTime[0].hour === 3 && heldPlainDateTime[0].toString() === "2020-01-02T03:00:00", 11);
  check(minePlainDateTime(new TaggedPlainDateTime(2020, 1, 2, 3)) === 3 + 1, 12);
  const valuePlainMonthDay = new Temporal.PlainMonthDay(1, 2);
  check(likePlainMonthDay(valuePlainMonthDay) === 2, 13);
  const heldPlainMonthDay: LikePlainMonthDay[] = [valuePlainMonthDay];
  check(heldPlainMonthDay[0].day === 2 && heldPlainMonthDay[0].toString() === "01-02", 14);
  check(minePlainMonthDay(new TaggedPlainMonthDay(1, 2)) === 2 + 1, 15);
  const valuePlainTime = new Temporal.PlainTime(3, 4);
  check(likePlainTime(valuePlainTime) === 4, 16);
  const heldPlainTime: LikePlainTime[] = [valuePlainTime];
  check(heldPlainTime[0].minute === 4 && heldPlainTime[0].toString() === "03:04:00", 17);
  check(minePlainTime(new TaggedPlainTime(3, 4)) === 4 + 1, 18);
  const valuePlainYearMonth = new Temporal.PlainYearMonth(2020, 1);
  check(likePlainYearMonth(valuePlainYearMonth) === 1, 19);
  const heldPlainYearMonth: LikePlainYearMonth[] = [valuePlainYearMonth];
  check(heldPlainYearMonth[0].month === 1 && heldPlainYearMonth[0].toString() === "2020-01", 20);
  check(minePlainYearMonth(new TaggedPlainYearMonth(2020, 1)) === 1 + 1, 21);
  const valueZonedDateTime = new Temporal.ZonedDateTime(1000000n, "UTC");
  check(likeZonedDateTime(valueZonedDateTime) === 1, 22);
  const heldZonedDateTime: LikeZonedDateTime[] = [valueZonedDateTime];
  check(heldZonedDateTime[0].epochMilliseconds === 1 && heldZonedDateTime[0].toString() === "1970-01-01T00:00:00.001+00:00[UTC]", 23);
  check(mineZonedDateTime(new TaggedZonedDateTime(1000000n, "UTC")) === 1 + 1, 24);
  check(later(new Temporal.PlainDate(2020, 1, 2)) === 2024, 25);
  check(later(new TaggedPlainDate(2020, 1, 2)) === 2024, 26);
  return failed;
}
