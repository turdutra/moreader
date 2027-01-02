import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import type { Alignment, VoiceModel } from '../api/follow';
import FollowVoiceDialog from '../components/FollowVoiceDialog.svelte';
import VoiceModelsAdmin from '../components/VoiceModelsAdmin.svelte';
import { dialogState } from './admin';

const alignment = (patch: Partial<Alignment> = {}): Alignment => ({
	state: 'none',
	progress: null,
	matched: null,
	language: 'en',
	model_installed: true,
	possible: true,
	reason: null,
	error: null,
	made_at: null,
	...patch
});

const model = (patch: Partial<VoiceModel> = {}): VoiceModel => ({
	language: 'en',
	name: 'English voice',
	licence: 'CC BY 4.0',
	licence_url: 'https://example.org/licence',
	source_url: 'https://example.org/model',
	size: 20_000_000,
	installed: true,
	installing: false,
	progress: null,
	error: null,
	...patch
});

const dialog = (a: Alignment, m = model()) =>
	render(FollowVoiceDialog, {
		props: { workId: 1, onclose: () => {}, initial: { alignment: a, models: [m] } }
	}).body;

describe('the "Follow the voice…" dialog', () => {
	it('offers the model first, with size and licence', () => {
		const state = alignment({ model_installed: false });
		const missing = model({ installed: false });
		expect(dialogState(state, [missing])).toMatchObject({ canStart: false, busy: false });
		const body = dialog(state, missing);
		expect(body).toContain('English voice');
		expect(body).toContain('CC BY 4.0');
		expect(body).toContain('Install the voice model');
		expect(body).not.toContain('>Start<');
	});

	it('asks again only while something runs', () => {
		expect(dialogState(alignment(), [model()]).busy).toBe(false);
		expect(dialogState(alignment({ state: 'queued' }), [model()]).busy).toBe(true);
		expect(
			dialogState(alignment({ model_installed: false }), [model({ installing: true })]).busy
		).toBe(true);
	});

	it('stops what runs, and uses a doubtful result only when told', () => {
		expect(dialog(alignment({ state: 'running', progress: 0.4 }))).toContain('Stop');
		const doubtful = dialog(alignment({ state: 'doubtful', matched: 0.62 }));
		expect(doubtful).toContain('62%');
		expect(doubtful).toContain('Use it all the same');
		expect(doubtful).toContain('Remove');
	});
});

describe('the installed voice models', () => {
	it('lists what is installed, and says how to get one', () => {
		expect(render(VoiceModelsAdmin, { props: { initial: [model()] } }).body).toContain(
			'English voice'
		);
		const none = render(VoiceModelsAdmin, {
			props: { initial: [model({ installed: false })] }
		}).body;
		expect(none).toContain('No voice model is installed');
	});
});
