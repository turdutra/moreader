import { expect, it } from 'vitest';
import { emptyFilters } from './filters';
import { filterLabels } from './labels';

it('names the filters in the order of the Filter dialog', () => {
	const labels = filterLabels(
		{
			...emptyFilters(),
			formats: ['epub'],
			genres: ['fantasy'],
			statuses: ['reading'],
			libraries: [2],
			languages: ['en'],
			showHidden: true
		},
		() => 'Comics'
	);
	expect(labels).toEqual(['Reading', 'EPUB', 'Fantasy', 'English', 'Comics', 'Show hidden']);
});
