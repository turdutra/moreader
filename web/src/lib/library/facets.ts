// The choices the Filter dialog counts: genres and languages, and the books to review.
import { getFacets, listWorks, type Facets } from '../api/works';
import { withNeedsReview } from '../organise/filter';
import { filtersText, type LibraryFilters } from './filters';

/**
 * A group is counted without its own condition, so that another of its choices can still be added.
 * `custom` is the builder's conditions as applied: ones still being written may not be a filter.
 */
export async function facetChoices(
	chosen: LibraryFilters,
	q: string,
	custom: string | null
): Promise<{ genres: Facets['genres']; languages: string[] }> {
	const count = (without: LibraryFilters) =>
		getFacets({
			q,
			filter: filtersText({ ...without, custom }),
			includeHidden: chosen.showHidden
		});
	const [g, l] = await Promise.all([
		count({ ...chosen, genres: [] }),
		count({ ...chosen, languages: [] })
	]);
	return { genres: g.genres, languages: l.languages.map((row) => row.code) };
}

/** How many books need review, or null when there is no such choice to offer. */
export async function reviewCount(chosen: LibraryFilters): Promise<number | null> {
	const found = await listWorks({ filter: withNeedsReview(null, true), limit: 1 });
	return found.total > 0 || chosen.needsReview ? found.total : null;
}
