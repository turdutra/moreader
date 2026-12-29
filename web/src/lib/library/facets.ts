// The choices the Filter dialog counts: genres, languages, shelves, tags and the books to review.
import { getFacets, listWorks, type Facets } from '../api/works';
import { withNeedsReview } from '../organise/filter';
import { filtersText, type LibraryFilters } from './filters';

export interface Choices {
	genres: Facets['genres'];
	languages: string[];
	/** How many of the matching books each of my shelves has. */
	shelves: Record<number, number>;
	/** The tags of most books. */
	tags: NonNullable<Facets['tags']>;
}

export const NO_CHOICES: Choices = { genres: [], languages: [], shelves: {}, tags: [] };

/**
 * A group is counted without its own condition, so that another of its choices can still be added.
 * `custom` is the builder's conditions as applied: ones still being written may not be a filter.
 */
export async function facetChoices(
	chosen: LibraryFilters,
	q: string,
	custom: string | null
): Promise<Choices> {
	// Groups with nothing chosen leave the same filter: asked for once.
	const asked = new Map<string, Promise<Facets>>();
	const count = (without: LibraryFilters) => {
		const filter = filtersText({ ...without, custom });
		const known = asked.get(filter ?? '');
		if (known) return known;
		const next = getFacets({ q, filter, includeHidden: chosen.showHidden });
		asked.set(filter ?? '', next);
		return next;
	};
	const [g, l, s, tags] = await Promise.all([
		count({ ...chosen, genres: [] }),
		count({ ...chosen, languages: [] }),
		count({ ...chosen, shelves: [] }),
		count({ ...chosen, tags: [] })
	]);
	return {
		genres: g.genres,
		languages: l.languages.map((row) => row.code),
		shelves: Object.fromEntries((s.shelves ?? []).map((row) => [row.id, row.count])),
		tags: tags.tags ?? []
	};
}

/** The tags that contain `text`, under the other choices. */
export async function findTags(
	chosen: LibraryFilters,
	q: string,
	custom: string | null,
	text: string
): Promise<Choices['tags']> {
	const found = await getFacets({
		q,
		filter: filtersText({ ...chosen, tags: [], custom }),
		includeHidden: chosen.showHidden,
		tagQ: text
	});
	return found.tags ?? [];
}

/** How many books need review, or null when there is no such choice to offer. */
export async function reviewCount(chosen: LibraryFilters): Promise<number | null> {
	const found = await listWorks({ filter: withNeedsReview(null, true), limit: 1 });
	return found.total > 0 || chosen.needsReview ? found.total : null;
}
