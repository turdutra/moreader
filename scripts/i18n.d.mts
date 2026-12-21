// Types of scripts/i18n.mjs, for the web tests that use it.
export type Locale = 'en' | 'pt-BR';
export type Catalogs = Map<Locale, Map<string, string>>;
export type Part = { type: string; value?: string; name?: string };
export declare const ROOT: string;
export declare const LOCALES: Locale[];
export declare function flatten(tree: object): Map<string, string>;
export declare function parse(message: string): Part[];
export declare function argsOf(parts: Part[]): Map<string, string>;
export declare function loadCatalogs(sources: Record<Locale, object>): Catalogs;
export declare function readSources(root?: string): Record<Locale, object>;
export declare function outputs(catalogs: Catalogs, root?: string): Map<string, string>;
export declare function staleFiles(catalogs: Catalogs, root?: string): string[];
export declare function escapeAndroid(text: string): string;
export declare function androidResource(
	name: string,
	english: string,
	message: string,
	locale?: Locale
): string;
export declare function hardcodedKotlin(
	source: string,
	path?: string
): { line: number; text: string }[];
export declare function xmlResources(
	xml: string,
	translatableOnly?: boolean
): Map<string, string>;
export declare function unknownResources(
	current: string,
	generated: string
): { key: string; text: string }[];
export declare function reportStrayResources(root?: string): string[];
export declare function lostNumberTypes(
	current: string,
	generated: string
): { key: string; index: string; type: string }[];
export declare function reportAndroid(root?: string): string[];
