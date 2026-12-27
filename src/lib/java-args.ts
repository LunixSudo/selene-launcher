/**
 * Players can turn these flags on individually. Each one works on Java 8 and newer unless noted.
 */
export const JAVA_FLAGS = {
  g1: ["-XX:+UseG1GC", "-XX:MaxGCPauseMillis=50"],
  zgc: ["-XX:+UseZGC"],
  g1Mixed: [
    "-XX:G1HeapWastePercent=5",
    "-XX:G1MixedGCCountTarget=4",
    "-XX:G1MixedGCLiveThresholdPercent=90",
  ],
  parallelRef: ["-XX:+ParallelRefProcEnabled"],
  dedupe: ["-XX:+UseStringDeduplication"],
  explicitGc: ["-XX:+DisableExplicitGC"],
  preTouch: ["-XX:+AlwaysPreTouch"],
  perfData: ["-XX:+PerfDisableSharedMem"],
  codeCache: ["-XX:ReservedCodeCacheSize=400M", "-XX:+UseCodeCacheFlushing"],
  numa: ["-XX:+UseNUMA"],
  ipv4: ["-Djava.net.preferIPv4Stack=true"],
  utf8: ["-Dfile.encoding=UTF-8"],
} as const;

export type JavaFlag = keyof typeof JAVA_FLAGS;

/** Java won't start with two garbage collectors selected. Only allow one of these flags. */
export const COLLECTORS: JavaFlag[] = ["g1", "zgc"];

function tokens(args: string): string[] {
  return args.match(/(?:[^\s"]|"[^"]*"?)+/g) ?? [];
}

export function hasFlag(args: string, flag: JavaFlag): boolean {
  const present = tokens(args);
  return JAVA_FLAGS[flag].every((token) => present.includes(token));
}

/** Adds or removes the flag's arguments. Keep one space between arguments and trim both ends. */
export function toggleFlag(args: string, flag: JavaFlag, on: boolean): string {
  const removed: string[] = [...JAVA_FLAGS[flag]];
  if (on && COLLECTORS.includes(flag)) {
    for (const other of COLLECTORS) {
      removed.push(...JAVA_FLAGS[other]);
    }
  }
  const rest = tokens(args).filter((token) => !removed.includes(token));
  return (on ? [...rest, ...JAVA_FLAGS[flag]] : rest).join(" ");
}
