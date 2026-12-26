/** Packs files, given as names and contents, into a zip. */
export function zip(files: Record<string, string>, options?: { compress?: boolean }): Buffer;
/** Lists what `zip` packed, as text to compare. */
export function unpack(buffer: Buffer): string;
