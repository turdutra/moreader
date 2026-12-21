// Component tests for the rating widgets and the charts: rendered on the server side.
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import BarChart from './BarChart.svelte';
import StarRating from './StarRating.svelte';
import Stars from './Stars.svelte';

describe('Stars', () => {
	it('draws five stars and says the rating in words', () => {
		const html = render(Stars, { props: { halfStars: 7 } }).body;
		expect(html).toContain('aria-label="Rated 3.5 out of 5 stars"');
		expect(html.match(/class="empty[ "]/g)).toHaveLength(5);
		expect(html.match(/class="full[ "]/g)).toHaveLength(5);
		expect(html).toContain('width="70"'); // 7 half stars: 70 of 100 units are filled
	});

	it('can be hidden from screen readers next to its own text', () => {
		const html = render(Stars, { props: { halfStars: 4, decorative: true } }).body;
		expect(html).toContain('aria-hidden="true"');
		expect(html).not.toContain('aria-label');
	});
});

describe('StarRating', () => {
	it('is a keyboard slider with the rating as its value', () => {
		const html = render(StarRating, { props: { value: 5, onpick: () => {} } }).body;
		expect(html).toContain('role="slider"');
		expect(html).toContain('tabindex="0"');
		expect(html).toContain('aria-valuenow="5"');
		expect(html).toContain('aria-valuetext="2.5 out of 5 stars"');
		expect(html).toContain('Enter saves');
		// Clearing is a second click on the rating (confirmed in the page), not a button.
		expect(html).not.toContain('<button');
	});

	it('says so when there is no rating', () => {
		const html = render(StarRating, { props: { value: 0, onpick: () => {} } }).body;
		expect(html).toContain('aria-valuetext="Not rated"');
	});

	it('leaves the tab order when disabled', () => {
		const html = render(StarRating, {
			props: { value: 3, onpick: () => {}, disabled: true }
		}).body;
		expect(html).toContain('tabindex="-1"');
	});
});

describe('BarChart', () => {
	const props = {
		title: 'Books finished per month in 2024',
		labels: ['Jan', 'Feb', 'Mar'],
		fullLabels: ['January', 'February', 'March'],
		series: [
			{ key: 'ebook', label: 'Ebook', color: 'var(--chart-ebook)', values: [2, 0, 1] },
			{ key: 'audiobook', label: 'Audiobook', color: 'var(--chart-audiobook)', values: [1, 0, 0] }
		]
	};

	it('is an image with a text summary and a legend for two series', () => {
		const html = render(BarChart, { props }).body;
		expect(html).toContain('role="img"');
		expect(html).toContain('Books finished per month in 2024. 4 books in all.');
		expect(html).toContain('>Ebook<');
		expect(html).toContain('>Audiobook<');
	});

	it('has a table with every value as the text alternative', () => {
		const html = render(BarChart, { props }).body;
		expect(html).toContain('<table');
		expect(html).toMatch(/<th scope="row"[^>]*>January<\/th>/);
		expect(html).toMatch(/<td[^>]*>2<\/td>/);
	});

	it('draws a bar only where there is something and has no legend for one series', () => {
		const html = render(BarChart, {
			props: { ...props, series: [props.series[0]], unit: 'rating' }
		}).body;
		expect(html).not.toContain('class="legend');
		expect(html.match(/<rect[^>]*fill="var\(--chart-ebook\)"/g)).toHaveLength(2);
	});

	it('survives no data', () => {
		const html = render(BarChart, { props: { ...props, labels: [], series: [] } }).body;
		expect(html).toContain('0 books in all');
	});
});
