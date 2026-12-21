// The annotations of one item as the reader or the player shows them: loaded once, then kept in
// step with every change. A failed change is reported and leaves the list as it was.
import { api, type Api } from '../api/client';
import {
	createAnnotation,
	deleteAnnotation,
	listAnnotations,
	updateAnnotation,
	type Annotation,
	type AnnotationPatch,
	type NewAnnotation
} from '../api/reader2';
import { errorMessage } from '../format';
import { sortAnnotations, withAnnotation, withoutAnnotation } from './list';

export class AnnotationStore {
	list = $state<Annotation[]>([]);
	error = $state<string | null>(null);
	loading = $state(true);

	constructor(
		private readonly itemId: number,
		private readonly client: Api = api
	) {}

	async load(): Promise<void> {
		try {
			const loaded = await listAnnotations(this.itemId, undefined, this.client);
			// Keep what was added while the list was on its way.
			const added = this.list.filter((a) => !loaded.some((b) => b.id === a.id));
			this.list = sortAnnotations([...loaded, ...added]);
			this.error = null;
		} catch (e) {
			this.error = errorMessage(e);
		} finally {
			this.loading = false;
		}
	}

	async add(input: NewAnnotation): Promise<Annotation | null> {
		return this.attempt(async () => {
			const made = await createAnnotation(this.itemId, input, this.client);
			this.list = withAnnotation(this.list, made);
			return made;
		});
	}

	async update(id: string, patch: AnnotationPatch): Promise<Annotation | null> {
		return this.attempt(async () => {
			const changed = await updateAnnotation(id, patch, this.client);
			this.list = withAnnotation(this.list, changed);
			return changed;
		});
	}

	async remove(id: string): Promise<boolean> {
		const done = await this.attempt(async () => {
			await deleteAnnotation(id, this.client);
			this.list = withoutAnnotation(this.list, id);
			return true;
		});
		return done === true;
	}

	private async attempt<T>(change: () => Promise<T>): Promise<T | null> {
		this.error = null;
		try {
			return await change();
		} catch (e) {
			this.error = errorMessage(e);
			return null;
		}
	}
}
