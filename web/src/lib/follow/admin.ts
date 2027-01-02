// What the "Follow the voice…" dialog shows (ADR 0040, level 2). Pure.
import type { Alignment, VoiceModel } from '../api/follow';

export interface DialogState {
	/** The model this book needs, while it is not installed. */
	missing: VoiceModel | null;
	/** Something runs on the server: ask again in a few seconds. */
	busy: boolean;
	canStart: boolean;
	canStop: boolean;
	canAccept: boolean;
	canRemove: boolean;
}

export function dialogState(alignment: Alignment, models: VoiceModel[]): DialogState {
	const model = models.find((m) => m.language === alignment.language) ?? null;
	const running = alignment.state === 'queued' || alignment.state === 'running';
	return {
		missing: alignment.model_installed ? null : model,
		busy: running || (model?.installing ?? false),
		canStart:
			alignment.model_installed && (alignment.state === 'none' || alignment.state === 'failed'),
		canStop: running,
		canAccept: alignment.state === 'doubtful',
		canRemove:
			alignment.state === 'done' || alignment.state === 'doubtful' || alignment.state === 'failed'
	};
}

export const percent = (share: number | null) => Math.round((share ?? 0) * 100);
