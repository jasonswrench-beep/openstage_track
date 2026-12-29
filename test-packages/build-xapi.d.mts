/** The files of a cmi5 lesson, for a website of its own. */
export function lessonFiles(): Record<string, string>;
/** The course structure of the baseline course, with its lesson at another address. */
export function courseStructure(url: string): string;
