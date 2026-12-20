<script module lang="ts">
	export interface BuilderState {
		/** The filter to send, or null when there is no condition yet. */
		json: unknown | null;
		/** Good: no mistake the browser or the server found. */
		valid: boolean;
		/** How many books match, once the server said. */
		matches: number | null;
	}
</script>

<script lang="ts">
	// The filter builder (ADR 0014): "match all/any of" a list of conditions, each with the input
	// that suits it, a live count from `POST /filters/validate`, the server's own error next to the
	// condition it is about, and a JSON view for filters the rows cannot show. It reports the JSON
	// it builds (and whether it is good) to its parent through `onstate`.
	import { onMount, untrack } from 'svelte';
	import type { LibrarySummary } from '../api/libraries';
	import { validateFilter } from '../api/organise';
	import { errorMessage } from '../format';
	import { folders, loadFolders } from '../organise/folders.svelte';
	import {
		FIELDS,
		KINDS,
		MAX_TEXT,
		READ_STATUSES,
		TEXT_FIELDS,
		emptyModel,
		fieldLabel,
		locateIssue,
		newCondition,
		parseFilter,
		parseFilterText,
		toJson,
		validateModel,
		type AgeMode,
		type Condition,
		type FieldName,
		type FilterModel,
		type Issue,
		type Match
	} from '../organise/filter';

	interface Props {
		/** The filter to start from (the server's JSON), or null for an empty one. */
		initial?: unknown | null;
		libraries?: LibrarySummary[];
		/** The age ratings, most permissive first (`/info`). */
		ageRatings?: string[];
		onstate?: (state: BuilderState) => void;
	}

	let { initial = null, libraries = [], ageRatings = [], onstate }: Props = $props();

	const start = untrack(() =>
		initial === null ? { model: emptyModel(), reason: '' } : parseFilter(initial)
	);
	let model = $state<FilterModel>(start.model ?? emptyModel());
	// A filter the rows cannot show starts in the JSON view.
	let jsonView = $state(start.model === null);
	let jsonText = $state(
		untrack(() =>
			initial === null || start.model !== null ? '' : JSON.stringify(initial, null, 2)
		)
	);
	let jsonNote = $state<string | null>(start.model === null ? start.reason : null);

	let issues = $state<Issue[]>([]);
	let checking = $state(false);
	let matches = $state<number | null>(null);
	let networkError = $state<string | null>(null);

	onMount(() => void loadFolders());

	const pickableFolders = $derived(folders.list.filter((f) => f.kind === 'folder'));

	/** The JSON the current view stands for: from the rows, or the text (null if it is not JSON). */
	const json = $derived.by((): unknown | null => {
		if (!jsonView) return toJson(model);
		if (jsonText.trim() === '') return null;
		try {
			return JSON.parse(jsonText);
		} catch {
			return undefined;
		}
	});

	let generation = 0;
	let timer: ReturnType<typeof setTimeout> | undefined;

	function report(valid: boolean, sent: unknown | null) {
		onstate?.({ json: sent, valid, matches });
	}

	// Check after every change: the browser first, then (after a pause) the server.
	$effect(() => {
		const current = json;
		const rows = jsonView ? [] : validateModel($state.snapshot(model));
		void model.match;
		clearTimeout(timer);
		const mine = ++generation;
		untrack(() => {
			networkError = null;
			if (current === undefined) {
				issues = [{ index: null, message: 'That is not valid JSON.' }];
				matches = null;
				checking = false;
				report(false, null);
				return;
			}
			if (rows.length > 0) {
				issues = rows;
				matches = null;
				checking = false;
				report(false, current);
				return;
			}
			if (current === null) {
				issues = [];
				matches = null;
				checking = false;
				report(true, null);
				return;
			}
			checking = true;
			report(false, current); // not good until the server has said so
			timer = setTimeout(async () => {
				try {
					const result = await validateFilter(current);
					if (mine !== generation) return;
					if (result.valid) {
						issues = [];
						matches = result.matches ?? null;
						report(true, current);
					} else {
						issues = [locateIssue(result.path, result.message ?? 'The filter is not valid.')];
						matches = null;
						report(false, current);
					}
				} catch (e) {
					if (mine !== generation) return;
					networkError = errorMessage(e);
					matches = null;
					report(false, current);
				} finally {
					if (mine === generation) checking = false;
				}
			}, 350);
		});
		return () => clearTimeout(timer);
	});

	function issueFor(index: number): string | null {
		return issues.find((i) => i.index === index)?.message ?? null;
	}

	const generalIssues = $derived(
		issues.filter((i) => i.index === null || i.index >= model.conditions.length)
	);

	function add(event: Event) {
		const select = event.currentTarget as HTMLSelectElement;
		const field = select.value as FieldName;
		select.value = '';
		if (field) model.conditions.push(newCondition(field));
	}

	function set(index: number, next: Condition) {
		model.conditions[index] = next;
	}

	function remove(index: number) {
		model.conditions.splice(index, 1);
	}

	function toggle<T>(list: T[], value: T, on: boolean): T[] {
		const rest = list.filter((v) => v !== value);
		return on ? [...list, value] : rest;
	}

	function changeField(index: number, event: Event) {
		set(index, newCondition((event.currentTarget as HTMLSelectElement).value as FieldName));
	}

	function setMatch(event: Event) {
		model.match = (event.currentTarget as HTMLSelectElement).value as Match;
	}

	function toNumber(value: string): number | null {
		return value === '' ? null : Number(value);
	}

	// Rows <-> JSON view. Going back to the rows needs a filter they can show.
	function showJson() {
		const current = toJson(model);
		jsonText = current === null ? '' : JSON.stringify(current, null, 2);
		jsonNote = null;
		jsonView = true;
	}

	function showRows() {
		if (jsonText.trim() === '') {
			model = emptyModel();
			jsonNote = null;
			jsonView = false;
			return;
		}
		const parsed = parseFilterText(jsonText);
		if (parsed.model === null) {
			jsonNote = parsed.reason;
			return;
		}
		model = parsed.model;
		jsonNote = null;
		jsonView = false;
	}

	const HALF_STARS = Array.from({ length: 10 }, (_, i) => i + 1);
	const AGE_MODES: readonly { value: AgeMode; label: string }[] = [
		{ value: 'max', label: 'up to' },
		{ value: 'exact', label: 'exactly' },
		{ value: 'unrated', label: 'unrated' }
	];
</script>

<div class="builder" data-testid="filter-builder">
	{#if jsonView}
		<label class="field">
			Filter (JSON)
			<textarea
				rows="10"
				spellcheck="false"
				aria-invalid={json === undefined}
				bind:value={jsonText}
				oninput={() => (jsonNote = null)}></textarea>
		</label>
		{#if jsonNote}<p class="issue">{jsonNote}</p>{/if}
		<p class="muted small">
			For filters the rows cannot show, such as groups inside groups. Fields: kind, library_id,
			author, narrator, series, genre, tag, language, age_rating, read_status, rating, finished_on,
			added_at, has_progress, in_collection, text.
		</p>
		<div>
			<button class="btn secondary small" type="button" onclick={showRows}>Show as rows</button>
		</div>
	{:else}
		<div class="row match">
			<label for="fb-match">Show books that match</label>
			<select id="fb-match" value={model.match} onchange={setMatch}>
				<option value="all">all</option>
				<option value="any">any</option>
			</select>
			<span>of these conditions:</span>
		</div>

		{#if model.conditions.length === 0}
			<p class="muted">No conditions yet: every book matches. Add one below.</p>
		{/if}

		<ol class="conditions">
			{#each model.conditions as c, i (i)}
				<li class={{ bad: issueFor(i) !== null }} data-testid="condition">
					<div class="cond-head">
						<label class="visually-hidden" for="fb-field-{i}">Condition {i + 1}</label>
						<select id="fb-field-{i}" value={c.field} onchange={(e) => changeField(i, e)}>
							{#each FIELDS as f (f.field)}
								<option value={f.field}>{f.label}</option>
							{/each}
						</select>
						<button
							class="btn secondary small"
							type="button"
							onclick={() => remove(i)}
							aria-label="Remove condition {i + 1}: {fieldLabel(c.field)}"
						>
							Remove
						</button>
					</div>

					<div class="cond-body">
						{#if c.field === 'kind'}
							<fieldset class="checks">
								<legend class="visually-hidden">Formats</legend>
								{#each KINDS as k (k.value)}
									<label>
										<input
											type="checkbox"
											checked={c.values.includes(k.value)}
											onchange={(e) =>
												set(i, {
													...c,
													values: toggle(c.values, k.value, e.currentTarget.checked)
												})}
										/>
										{k.label}
									</label>
								{/each}
							</fieldset>
						{:else if c.field === 'library_id'}
							<fieldset class="checks">
								<legend class="visually-hidden">Libraries</legend>
								{#each libraries as lib (lib.id)}
									<label>
										<input
											type="checkbox"
											checked={c.values.includes(lib.id)}
											onchange={(e) =>
												set(i, { ...c, values: toggle(c.values, lib.id, e.currentTarget.checked) })}
										/>
										{lib.name}
									</label>
								{/each}
								{#if libraries.length === 0}<span class="muted">No libraries to pick.</span>{/if}
							</fieldset>
						{:else if c.field === 'read_status'}
							<fieldset class="checks">
								<legend class="visually-hidden">Reading status</legend>
								{#each READ_STATUSES as s (s.value)}
									<label>
										<input
											type="checkbox"
											checked={c.values.includes(s.value)}
											onchange={(e) =>
												set(i, {
													...c,
													values: toggle(c.values, s.value, e.currentTarget.checked)
												})}
										/>
										{s.label}
									</label>
								{/each}
							</fieldset>
						{:else if TEXT_FIELDS.includes(c.field) && 'value' in c && typeof c.value === 'string'}
							<label class="visually-hidden" for="fb-text-{i}">{fieldLabel(c.field)}</label>
							<input
								id="fb-text-{i}"
								value={c.value}
								maxlength={MAX_TEXT}
								placeholder={c.field === 'language' ? 'en' : 'Type a word or a name'}
								oninput={(e) => set(i, { ...c, value: e.currentTarget.value } as Condition)}
							/>
						{:else if c.field === 'age_rating'}
							<select
								aria-label="How to compare the age rating"
								value={c.mode}
								onchange={(e) => set(i, { ...c, mode: e.currentTarget.value as AgeMode })}
							>
								{#each AGE_MODES as m (m.value)}
									<option value={m.value}>{m.label}</option>
								{/each}
							</select>
							{#if c.mode !== 'unrated'}
								{#if ageRatings.length > 0}
									<select
										aria-label="Age rating"
										value={c.value}
										onchange={(e) => set(i, { ...c, value: e.currentTarget.value })}
									>
										<option value="">Pick a rating…</option>
										{#each ageRatings as r (r)}
											<option value={r}>{r}</option>
										{/each}
									</select>
								{:else}
									<input
										aria-label="Age rating"
										value={c.value}
										placeholder="Teen"
										oninput={(e) => set(i, { ...c, value: e.currentTarget.value })}
									/>
								{/if}
							{/if}
						{:else if c.field === 'rating'}
							<select
								aria-label="My rating"
								value={c.mode}
								onchange={(e) =>
									set(i, { ...c, mode: e.currentTarget.value === 'none' ? 'none' : 'range' })}
							>
								<option value="range">between</option>
								<option value="none">not rated</option>
							</select>
							{#if c.mode === 'range'}
								<select
									aria-label="Lowest rating"
									value={c.min === null ? '' : String(c.min)}
									onchange={(e) => set(i, { ...c, min: toNumber(e.currentTarget.value) })}
								>
									<option value="">any</option>
									{#each HALF_STARS as h (h)}<option value={String(h)}>{h / 2} ★</option>{/each}
								</select>
								<span>and</span>
								<select
									aria-label="Highest rating"
									value={c.max === null ? '' : String(c.max)}
									onchange={(e) => set(i, { ...c, max: toNumber(e.currentTarget.value) })}
								>
									<option value="">any</option>
									{#each HALF_STARS as h (h)}<option value={String(h)}>{h / 2} ★</option>{/each}
								</select>
							{/if}
						{:else if c.field === 'finished_on' || c.field === 'added_at'}
							<label>
								<span class="muted small">From</span>
								<input
									type="date"
									value={c.from}
									onchange={(e) => set(i, { ...c, from: e.currentTarget.value })}
								/>
							</label>
							<label>
								<span class="muted small">To</span>
								<input
									type="date"
									value={c.to}
									onchange={(e) => set(i, { ...c, to: e.currentTarget.value })}
								/>
							</label>
						{:else if c.field === 'has_progress'}
							<select
								aria-label="Started"
								value={c.value ? 'yes' : 'no'}
								onchange={(e) => set(i, { ...c, value: e.currentTarget.value === 'yes' })}
							>
								<option value="yes">I have started it</option>
								<option value="no">I have not started it</option>
							</select>
						{:else if c.field === 'in_collection'}
							<select
								aria-label="Folder"
								value={c.id === null ? '' : String(c.id)}
								onchange={(e) => set(i, { ...c, id: toNumber(e.currentTarget.value) })}
							>
								<option value="">Pick a folder…</option>
								{#each pickableFolders as f (f.id)}
									<option value={String(f.id)}>
										{f.name}{f.mine ? '' : ` (${f.owner ?? 'shared'})`}
									</option>
								{/each}
							</select>
						{/if}
					</div>
					{#if issueFor(i)}<p class="issue" data-testid="issue">{issueFor(i)}</p>{/if}
				</li>
			{/each}
		</ol>

		<div class="row">
			<label class="visually-hidden" for="fb-add">Add a condition</label>
			<select id="fb-add" onchange={add}>
				<option value="">Add a condition…</option>
				{#each FIELDS as f (f.field)}
					<option value={f.field}>{f.label}</option>
				{/each}
			</select>
			<button class="btn secondary small" type="button" onclick={showJson}>Edit as JSON</button>
		</div>
	{/if}

	{#each generalIssues as problem (problem.message)}
		<p class="issue" data-testid="issue">{problem.message}</p>
	{/each}
	{#if networkError}<p class="issue">{networkError}</p>{/if}

	<p class="preview" role="status" aria-live="polite" data-testid="preview">
		{#if checking}
			Checking…
		{:else if matches !== null}
			{matches} {matches === 1 ? 'book matches' : 'books match'} now.
		{/if}
	</p>
</div>

<style>
	.builder {
		display: grid;
		gap: 0.9rem;
	}

	.match {
		gap: 0.5rem;
	}

	.conditions {
		display: grid;
		gap: 0.6rem;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.conditions li {
		display: grid;
		gap: 0.5rem;
		padding: 0.6rem 0.75rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		background: var(--bg);
	}

	.conditions li.bad {
		border-color: var(--danger);
	}

	.cond-head {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		justify-content: space-between;
	}

	.cond-body {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 0.75rem;
		align-items: end;
	}

	.cond-body input:not([type='checkbox']) {
		flex: 1 1 12rem;
	}

	.checks {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 1rem;
		margin: 0;
		padding: 0;
		border: 0;
	}

	.checks label {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
	}

	label:has(input[type='date']) {
		display: grid;
		gap: 0.15rem;
	}

	.issue {
		margin: 0;
		color: var(--danger);
		font-size: 0.9rem;
	}

	.preview {
		margin: 0;
		min-height: 1.5rem;
		color: var(--muted);
	}

	.small {
		font-size: 0.85rem;
	}

	textarea {
		font-family: var(--font-mono);
		font-size: 0.85rem;
	}
</style>
