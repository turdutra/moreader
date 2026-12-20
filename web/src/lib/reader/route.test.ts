import { describe, expect, it } from 'vitest';
import { bookFileHint, kindLabel, readerFor } from './route';

describe('which reader opens an item', () => {
	it('opens EPUB, MOBI/AZW3 and FB2 in the foliate-js reader', () => {
		expect(readerFor('epub')).toBe('ebook');
		expect(readerFor('mobi')).toBe('ebook');
		expect(readerFor('fb2')).toBe('ebook');
	});

	it('keeps PDF, comics and audio apart', () => {
		expect(readerFor('pdf')).toBe('pdf');
		expect(readerFor('comic')).toBe('comic');
		expect(readerFor('audio')).toBe('audio');
	});

	it('does not guess at a kind it does not know', () => {
		expect(readerFor('docx')).toBe('unsupported');
		expect(readerFor('')).toBe('unsupported');
	});
});

describe('the file foliate-js is given', () => {
	it('is an EPUB by default', () => {
		expect(bookFileHint('epub', '/lib/Dune.epub')).toEqual({
			name: 'book.epub',
			type: 'application/epub+zip'
		});
	});

	it('keeps the MOBI family extension', () => {
		expect(bookFileHint('mobi', '/lib/a.AZW3').name).toBe('book.azw3');
		expect(bookFileHint('mobi', '/lib/a.mobi').name).toBe('book.mobi');
		expect(bookFileHint('mobi', '/lib/a.kf8').name).toBe('book.kf8');
		expect(bookFileHint('mobi', '/lib/a.azw').name).toBe('book.azw');
		expect(bookFileHint('mobi', '/lib/odd').name).toBe('book.mobi');
		expect(bookFileHint('mobi', '/lib/a.mobi').type).toBe('application/x-mobipocket-ebook');
	});

	it('tells FB2 from zipped FB2, which foliate-js only knows by name', () => {
		expect(bookFileHint('fb2', '/lib/a.fb2')).toEqual({
			name: 'book.fb2',
			type: 'application/x-fictionbook+xml'
		});
		expect(bookFileHint('fb2', '/lib/a.fb2.zip')).toEqual({
			name: 'book.fb2.zip',
			type: 'application/x-zip-compressed-fb2'
		});
		expect(bookFileHint('fb2', '/lib/a.FBZ').name).toBe('book.fb2.zip');
	});
});

describe('kind names', () => {
	it('names the new kinds', () => {
		expect(kindLabel('comic')).toBe('Comic');
		expect(kindLabel('mobi')).toBe('MOBI');
		expect(kindLabel('fb2')).toBe('FB2');
		expect(kindLabel('epub')).toBe('EPUB');
		expect(kindLabel('weird')).toBe('weird');
	});
});
