import { afterEach, describe, expect, it } from 'vitest';
import type { ReadInfo } from '../api/reviews';
import { setLanguage } from '../i18n/index.svelte';
import {
	abandonedLine,
	finishError,
	finishForm,
	finishLine,
	finishPatch,
	pastRead,
	type FinishForm
} from './finish';

const read = (extra: Partial<ReadInfo>): ReadInfo => ({
	id: 1,
	work_id: 1,
	status: 'finished',
	date_precision: 'day',
	created_at: 0,
	updated_at: 0,
	...extra
});

afterEach(() => setLanguage(null));

describe('the finish line of a card', () => {
	it('says what each date is', () => {
		setLanguage('en');
		expect(finishLine(read({ finished_on: '2026-11-20' }))).toBe('Finished 20 Nov 2026');
		expect(finishLine(read({ finished_on: '2026-11-20', started_on: '2026-11-01' }))).toBe(
			'Finished 20 Nov 2026 · started 1 Nov'
		);
		// Another year is written out.
		expect(finishLine(read({ finished_on: '2026-01-03', started_on: '2025-12-30' }))).toBe(
			'Finished 3 Jan 2026 · started 30 Dec 2025'
		);
		expect(finishLine(read({ finished_on: '2026-03-01', date_precision: 'month' }))).toBe(
			'Finished in March 2026'
		);
		setLanguage('pt-BR');
		expect(finishLine(read({ finished_on: '2026-03-01', date_precision: 'month' }))).toBe(
			'Terminou em março de 2026'
		);
	});

	it('asks when there is no date', () => {
		expect(finishLine(null)).toBeNull();
		expect(finishLine(read({ date_precision: 'unknown' }))).toBeNull();
		expect(finishLine(read({ status: 'reading', started_on: '2026-01-01' }))).toBeNull();
	});

	it('has a line for a read given up', () => {
		setLanguage('en');
		expect(abandonedLine(read({ status: 'abandoned', finished_on: '2026-11-20' }))).toBe(
			'Abandoned 20 Nov 2026'
		);
		expect(
			abandonedLine(
				read({ status: 'abandoned', finished_on: '2026-03-01', date_precision: 'month' })
			)
		).toBe('Abandoned in March 2026');
		expect(abandonedLine(read({ status: 'abandoned' }))).toBeNull();
	});
});

describe('the editor of the dates', () => {
	const form = (extra: Partial<FinishForm>): FinishForm => ({
		mode: 'day',
		date: '2026-03-09',
		month: '2026-03',
		started: '',
		...extra
	});

	it('starts from the read, or from today', () => {
		expect(finishForm(null, '2026-12-22')).toEqual(form({ date: '2026-12-22', month: '2026-12' }));
		expect(
			finishForm(read({ finished_on: '2026-03-01', date_precision: 'month' }), '2026-12-22').mode
		).toBe('month');
	});

	it('refuses the future and an end before the start', () => {
		expect(finishError(form({}), '2026-12-22')).toBeNull();
		expect(finishError(form({ date: '2027-01-01' }), '2026-12-22')).not.toBeNull();
		expect(finishError(form({ started: '2026-03-10' }), '2026-12-22')).not.toBeNull();
		expect(finishError(form({ mode: 'month', started: '2026-03-20' }), '2026-12-22')).toBeNull();
		expect(finishError(form({ mode: 'unknown', date: '' }), '2026-12-22')).toBeNull();
	});

	it('sends the read what was chosen', () => {
		expect(finishPatch(form({ mode: 'month' }))).toEqual({
			status: 'finished',
			finished_on: '2026-03-01',
			started_on: null,
			date_precision: 'month'
		});
		expect(finishPatch(form({ mode: 'unknown', started: '2026-01-01' }))).toEqual({
			status: 'finished',
			date_precision: 'unknown'
		});
	});

	it('keeps an abandoned read abandoned', () => {
		const given = read({ status: 'abandoned', finished_on: '2026-03-09' });
		expect(finishForm(given, '2026-12-22').date).toBe('2026-03-09');
		expect(finishPatch(form({}), 'abandoned')).toMatchObject({ status: 'abandoned' });
	});

	it('creates the read of a review by month, then sets the day', () => {
		expect(pastRead(form({ mode: 'month' }))).toEqual({
			when: { year: 2026, month: 3 },
			then: null
		});
		expect(pastRead(form({})).then).toMatchObject({ finished_on: '2026-03-09' });
		expect(pastRead(form({ mode: 'unknown' }))).toEqual({ when: {}, then: null });
	});
});
