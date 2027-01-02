// The language of a chapter: hyphenation and sentence borders need one.

function valid(tag: string | null | undefined): tag is string {
	if (!tag) return false;
	try {
		return Intl.getCanonicalLocales(tag).length > 0;
	} catch {
		return false;
	}
}

/**
 * The `lang` a chapter gets: its own (`lang`, else `xml:lang`), else the book's. `null` when none
 * says: a guessed language would hyphenate wrongly.
 */
export function chapterLanguage(
	lang: string | null | undefined,
	xmlLang: string | null | undefined,
	book: (string | null | undefined)[]
): string | null {
	return [lang, xmlLang, ...book].find(valid) ?? null;
}
