// Types of i18n-hardcoded.mjs, for the test that uses it.
export declare function codeFindings(code: string): { line: number; text: string }[];
export declare function svelteFindings(source: string): { line: number; text: string }[];
export declare function findHardcoded(
	root?: string
): { file: string; line: number; text: string }[];
