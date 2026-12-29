import { expect, it } from 'vitest';
import { emptyFilters } from './filters';
import { filterLabels } from './labels';

it('names the filters in the order of the Filter dialog', () => {
	const labels = filterLabels(
		{
			...emptyFilters(),
			shelves: [7, 8],
			formats: ['ebook'],
			genres: ['fantasy'],
			tags: ['Greece'],
			statuses: ['reading'],
			libraries: [2],
			languages: ['en'],
			showHidden: true
		},
		() => 'Comics',
		(id) => (id === 7 ? 'Read next' : undefined)
	);
	expect(labels).toEqual([
		'Read next',
		'Shelf #8',
		'Reading',
		'Ebook',
		'Fantasy',
		'Greece',
		'English',
		'Comics',
		'Show hidden'
	]);
});
