// result: 0
// `toString` of `Temporal` takes TypeScript's options since `submilli-engine`
// 0.6.10 (SUB-2952, SUB-2603, INT-617), and a class over one of `Temporal`
// overrides it with the options or without them.
let failures = 0;
function expect(got: string, wanted: string): void {
  if (got !== wanted) {
    console.log(`${got}, not ${wanted}`);
    failures++;
  }
}
class Day extends Temporal.PlainDate {
  toString(options?: Temporal.PlainDateToStringOptions): string {
    return `<${super.toString(options)}>`;
  }
}
class Minute extends Temporal.PlainTime {
  toString(): string {
    return "at " + super.toString({ smallestUnit: "minute" });
  }
}
function main(): number {
  const always: Temporal.PlainDateToStringOptions = { calendarName: "always" };
  const day: Temporal.PlainDate = new Day(2024, 1, 2);
  expect(day.toString(always), "<2024-01-02[u-ca=iso8601]>");
  expect(`${day}`, "<2024-01-02>");
  const minute: Temporal.PlainTime = new Minute(1, 2, 3);
  expect(minute.toString({ fractionalSecondDigits: 3 }), "at 01:02");
  expect(String(minute), "at 01:02");
  const time = new Temporal.PlainTime(1, 2, 59, 600);
  expect(time.toString({ fractionalSecondDigits: 2 }), "01:02:59.60");
  expect(time.toString({ smallestUnit: "second", roundingMode: "ceil" }), "01:03:00");
  expect(time.toString({ smallestUnit: "minute" }), "01:02");
  const dateTime = new Temporal.PlainDateTime(2024, 5, 6, 7, 8, 9);
  expect(dateTime.toString({ smallestUnit: "minute", calendarName: "critical" }), "2024-05-06T07:08[!u-ca=iso8601]");
  expect(new Temporal.PlainYearMonth(2024, 5).toString({ calendarName: "always" }), "2024-05-01[u-ca=iso8601]");
  expect(new Temporal.PlainMonthDay(5, 6).toString({ calendarName: "never" }), "05-06");
  const instant = Temporal.Instant.from("2024-01-02T03:04:05.678Z");
  expect(instant.toString({ smallestUnit: "second" }), "2024-01-02T03:04:05Z");
  expect(instant.toString({ timeZone: "UTC", fractionalSecondDigits: 0 }), "2024-01-02T03:04:05+00:00");
  const zoned = instant.toZonedDateTimeISO("UTC");
  expect(zoned.toString({ offset: "never", timeZoneName: "never", smallestUnit: "minute" }), "2024-01-02T03:04");
  expect(instant.toString(), "2024-01-02T03:04:05.678Z");
  return failures;
}
