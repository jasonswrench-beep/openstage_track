/** What must be the same in two runs: everything but clock times, server addresses and identifiers made for each launch. */
export const steady = (value: unknown): unknown =>
  JSON.parse(
    JSON.stringify(value, (key, inner) => (["time", "created"].includes(key) ? undefined : inner))
      .replaceAll(/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g, "ID")
      .replaceAll(/127\.0\.0\.1:\d+\/[0-9a-f]{32}/g, "SERVER")
      .replaceAll(/\d{4}-\d\d-\d\dT[\d:.]+Z/g, "TIME"),
  );
