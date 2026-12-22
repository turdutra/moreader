<script lang="ts">
	// Offline dictionaries: what is installed, installing one (a background job on the server,
	// polled while it runs), rebuilding and removing.
	import { onMount, untrack } from 'svelte';
	import {
		cancelDictionaryJob,
		deleteDictionary,
		getDictionarySetup,
		listInstalledDictionaries,
		startDictionaryJob,
		type DictionaryJob,
		type DictionarySetup,
		type InstalledDictionary
	} from '../api/dictionaries';
	import {
		downloadFraction,
		hasTranslations,
		installedActions,
		isActive,
		jobText,
		languageName,
		targetNames,
		targetsFor
	} from '../dictionary/admin';
	import { errorMessage, formatBytes, formatTimestamp } from '../format';
	import { t } from '../i18n/index.svelte';
	import Menu from './Menu.svelte';

	interface Props {
		/** What to show before the first load (tests). */
		initial?: { setup: DictionarySetup; installed: InstalledDictionary[] };
	}

	let { initial }: Props = $props();

	const POLL_MS = 1000;

	let setup = $state<DictionarySetup | null>(untrack(() => initial?.setup ?? null));
	let installed = $state<InstalledDictionary[]>(untrack(() => initial?.installed ?? []));
	let loadError = $state<string | null>(null);
	/** Of something the admin asked for; the polling does not clear it. */
	let actionError = $state<string | null>(null);
	let busy = $state(false);
	let inflight: Promise<void> | null = null;

	let picked = $state('');
	/** Ticked for the dictionary that is added. */
	let more = $state<string[]>([]);
	let fromFile = $state(false);
	let confirming = $state<string | null>(null);
	/** The installed dictionary whose languages are being changed. */
	let editing = $state.raw<{ lang: string; targets: string[] } | null>(null);

	const job = $derived<DictionaryJob | null>(setup?.job ?? null);
	const active = $derived(isActive(job));
	const fraction = $derived(job ? downloadFraction(job) : null);
	/** The languages that can be added: not installed yet. */
	const choices = $derived(
		(setup?.languages ?? []).filter((l) => !installed.some((d) => d.lang === l.code))
	);
	const choice = $derived(choices.find((l) => l.code === picked) ?? choices[0]);
	const hasFile = $derived(typeof choice?.server_file_bytes === 'number');
	const useFile = $derived(hasFile && (fromFile || !choice?.downloadable));

	async function load() {
		if (inflight) await inflight;
		inflight = refresh();
		await inflight;
		inflight = null;
	}

	async function refresh() {
		try {
			// The job first: when it says "done", the list read after it has the new dictionary.
			const next = await getDictionarySetup();
			installed = await listInstalledDictionaries();
			setup = next;
			loadError = null;
		} catch (e) {
			loadError = errorMessage(e);
		}
	}

	onMount(load);

	$effect(() => {
		if (!active) return;
		// One request at a time.
		const timer = setInterval(() => void (inflight ?? load()), POLL_MS);
		return () => clearInterval(timer);
	});

	async function act(action: () => Promise<unknown>) {
		busy = true;
		actionError = null;
		try {
			await action();
		} catch (e) {
			actionError = errorMessage(e);
		}
		try {
			await load();
		} finally {
			busy = false;
		}
	}

	function add(event: SubmitEvent) {
		event.preventDefault();
		if (!choice) return;
		const lang = choice.code;
		const source = useFile ? 'server_file' : 'download';
		void act(async () => {
			await startDictionaryJob({ lang, targets: targetsFor(lang, more), source });
			picked = '';
			more = [];
			fromFile = false;
		});
	}

	function choose(dictionary: InstalledDictionary, action: string) {
		if (action === 'remove') {
			confirming = dictionary.lang;
			return;
		}
		if (action === 'languages') {
			editing = { lang: dictionary.lang, targets: [...dictionary.targets] };
			return;
		}
		const source = action === 'rebuild-file' ? 'server_file' : 'download';
		void act(() =>
			startDictionaryJob({ lang: dictionary.lang, targets: dictionary.targets, source })
		);
	}

	function remove(lang: string) {
		confirming = null;
		void act(() => deleteDictionary(lang));
	}

	const toggled = (list: string[], code: string, on: boolean) =>
		on ? [...list.filter((t) => t !== code), code] : list.filter((t) => t !== code);

	/** Build it again with the languages now ticked, from where a new one would come. */
	function changeLanguages() {
		if (!editing) return;
		const { lang, targets } = editing;
		const known = setup?.languages.find((l) => l.code === lang);
		editing = null;
		void act(() =>
			startDictionaryJob({
				lang,
				targets,
				source: known?.downloadable ? 'download' : 'server_file'
			})
		);
	}
</script>

{#snippet languages(ticked: string[], onchange: (next: string[]) => void)}
	<fieldset>
		<legend>{t('web.dictionaries.alsoShow')}</legend>
		{#each setup?.targets ?? [] as target (target.code)}
			<label class="check">
				<input
					type="checkbox"
					checked={ticked.includes(target.code)}
					onchange={(e) => onchange(toggled(ticked, target.code, e.currentTarget.checked))}
				/>
				{languageName(setup, target.code)}
			</label>
		{/each}
	</fieldset>
{/snippet}

<section class="card" aria-labelledby="dictionaries-h">
	<h2 id="dictionaries-h">{t('web.dictionaries.heading')}</h2>
	<p class="muted">{t('web.dictionaries.intro')}</p>
	{#if actionError ?? loadError}<p class="alert" role="alert">{actionError ?? loadError}</p>{/if}

	{#if job}
		<div class="job" data-testid="dictionary-job">
			<p
				class={job.state === 'failed' ? 'alert' : 'muted'}
				role={job.state === 'failed' ? 'alert' : 'status'}
			>
				{jobText(job, languageName(setup, job.lang))}
			</p>
			{#if active}
				<div class="row">
					<progress
						max="1"
						value={fraction ?? undefined}
						aria-label={t('web.dictionaries.progress')}
					></progress>
					<button
						class="btn secondary small"
						disabled={busy || job.state === 'cancelling'}
						onclick={() => act(cancelDictionaryJob)}
					>
						{t('common.cancel')}
					</button>
				</div>
			{/if}
		</div>
	{/if}

	{#if !setup}
		{#if !loadError}<p class="muted" role="status">{t('common.loading')}</p>{/if}
	{:else if installed.length === 0}
		<p class="muted">{t('web.dictionaries.none')}</p>
	{:else}
		<ul class="list">
			{#each installed as dictionary (dictionary.lang)}
				<li>
					<div class="what">
						<strong>{languageName(setup, dictionary.lang)}</strong>
						<div class="muted small">
							{dictionary.targets.length > 0
								? t('web.dictionaries.translations', {
										languages: targetNames(setup, dictionary.targets)
									})
								: t('web.dictionaries.noTranslations')}
							· {formatBytes(dictionary.size)} · {t('web.dictionaries.built', {
								when: formatTimestamp(dictionary.built_at)
							})}
						</div>
					</div>
					{#if confirming === dictionary.lang}
						<div
							class="row"
							role="group"
							aria-label={t('web.dictionaries.confirmGroup', {
								name: languageName(setup, dictionary.lang)
							})}
						>
							<span>
								{t('web.dictionaries.confirmQuestion', {
									name: languageName(setup, dictionary.lang)
								})}
							</span>
							<button
								class="btn danger small"
								disabled={busy}
								onclick={() => remove(dictionary.lang)}
							>
								{t('common.remove')}
							</button>
							<button class="btn secondary small" onclick={() => (confirming = null)}>
								{t('common.cancel')}
							</button>
						</div>
					{:else if editing?.lang === dictionary.lang}
						<div class="targets edit">
							{@render languages(editing.targets, (targets) => {
								if (editing) editing = { ...editing, targets };
							})}
							<div class="row">
								<button class="btn small" disabled={busy || active} onclick={changeLanguages}>
									{t('web.dictionaries.rebuild')}
								</button>
								<button class="btn secondary small" onclick={() => (editing = null)}>
									{t('common.cancel')}
								</button>
							</div>
						</div>
					{:else}
						<Menu
							label={t('web.dictionaries.manage', { name: languageName(setup, dictionary.lang) })}
							buttonClass="btn secondary small"
							sections={[
								{
									id: 'dictionary',
									items: installedActions(
										setup.languages.find((l) => l.code === dictionary.lang),
										active || busy
									)
								}
							]}
							onselect={(id) => choose(dictionary, id)}
						/>
					{/if}
				</li>
			{/each}
		</ul>
	{/if}

	{#if setup && choice}
		<form class="add" onsubmit={add}>
			<h3>{t('web.dictionaries.addHeading')}</h3>
			<div class="row">
				<label class="field">
					{t('web.dictionaries.bookLanguage')}
					<select
						value={choice.code}
						onchange={(e) => {
							picked = e.currentTarget.value;
							more = [];
							fromFile = false;
						}}
					>
						{#each choices as language (language.code)}
							<option value={language.code}>{languageName(setup, language.code)}</option>
						{/each}
					</select>
				</label>
				{#if hasTranslations(choice.code)}
					<details class="targets">
						<summary class="btn secondary">{t('web.dictionaries.moreLanguages')}</summary>
						{@render languages(more, (next) => (more = next))}
					</details>
				{/if}
				<button class="btn" type="submit" disabled={busy || active}>
					{t('web.dictionaries.add')}
				</button>
			</div>
			{#if hasFile}
				<label class="check">
					<input
						type="checkbox"
						checked={useFile}
						disabled={!choice.downloadable}
						onchange={(e) => (fromFile = e.currentTarget.checked)}
					/>
					{t('web.dictionaries.fromFile', { size: formatBytes(choice.server_file_bytes ?? 0) })}
				</label>
			{/if}
		</form>
	{/if}
</section>

<style>
	h3 {
		margin: 1.25rem 0 0.5rem;
		font-size: 1rem;
	}

	.list {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	.list li {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 1.5rem;
		align-items: center;
		justify-content: space-between;
		padding: 0.75rem 0;
	}

	.list li + li {
		border-top: 1px solid var(--border);
	}

	.what {
		min-width: 0;
		flex: 1 1 14rem;
	}

	.small {
		font-size: 0.85rem;
	}

	.job p {
		margin: 0 0 0.4rem;
	}

	progress {
		flex: 1 1 10rem;
		max-width: 24rem;
		accent-color: var(--accent);
	}

	.row {
		flex-wrap: wrap;
	}

	.add {
		display: grid;
		gap: 0.75rem;
		border-top: 1px solid var(--border);
		margin-top: 0.75rem;
	}

	.add .row {
		align-items: flex-end;
	}

	.targets summary {
		list-style: none;
	}

	.targets fieldset {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(8rem, 1fr));
		gap: 0.3rem 0.75rem;
		margin: 0.4rem 0 0;
		padding: 0.6rem;
		border: 1px solid var(--border);
		border-radius: var(--radius);
	}

	.check {
		display: flex;
		gap: 0.5rem;
		align-items: baseline;
		font-size: 0.9rem;
	}

	.edit {
		flex-basis: 100%;
		display: grid;
		gap: 0.5rem;
	}
</style>
