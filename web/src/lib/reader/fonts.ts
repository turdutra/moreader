// The files the chosen font is loaded from, as absolute addresses: a chapter is a `blob:` page of
// our origin, so our own files load there (`font-src 'self'`, ADR 0009).
//
// OpenDyslexic: Copyright (c) 2019-07-29, Abbie Gonzalez (https://abbiecod.es|support@abbiecod.es),
// with Reserved Font Name OpenDyslexic. SIL Open Font License 1.1; the licence text ships with the
// build (`/licenses/OpenDyslexic-OFL.txt`, scripts/copy-fonts.mjs).
import bold from '@fontsource/opendyslexic/files/opendyslexic-latin-700-normal.woff2?url';
import boldItalic from '@fontsource/opendyslexic/files/opendyslexic-latin-700-italic.woff2?url';
import italic from '@fontsource/opendyslexic/files/opendyslexic-latin-400-italic.woff2?url';
import regular from '@fontsource/opendyslexic/files/opendyslexic-latin-400-normal.woff2?url';
import { fontFileUrl } from '../api/fonts';
import { ownFontId, type FontChoice, type FontFace } from './settings';

export function fontFaces(font: FontChoice, origin: string): FontFace[] {
	const at = (url: string) => new URL(url, origin).href;
	if (font === 'dyslexic') {
		return [
			{ url: at(regular), weight: 400 },
			{ url: at(italic), weight: 400, style: 'italic' },
			{ url: at(bold), weight: 700 },
			{ url: at(boldItalic), weight: 700, style: 'italic' }
		];
	}
	const id = ownFontId(font);
	return id === null ? [] : [{ url: at(fontFileUrl(id)) }];
}
