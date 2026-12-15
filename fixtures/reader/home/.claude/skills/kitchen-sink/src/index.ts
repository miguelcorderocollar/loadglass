// Entry point.
interface Options {
  verbose: boolean;
}

export function run(options: Options): number {
  const count = 42;
  return options.verbose ? count : 0;
}
