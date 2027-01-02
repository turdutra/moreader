<script lang="ts">
	// Journal > Words (ADR 0039 slice 7): what was looked up while reading.
	import { resolve } from '$app/paths';
	import {
		deleteWord,
		listWords,
		setWordKnown,
		wordsExportUrl,
		type Word
	} from '../../../lib/api/words';
	import Menu from '../../../lib/components/Menu.svelte';
	import { errorMessage } from '../../../lib/format';
	import { t } from '../../../lib/i18n/index.svelte';
	import { wordHref } from '../../../lib/journal/words';

	const PAGE = 100;
	const DELAY_MS = 300;

	let search = $state('');
	let query = $state('');
	let known = $state<'all' | 'known' | 'unknown'>('all');
	let words = $state<Word[]>([]);
	let total = $state(0);
	let loading = $state(true);
	let error = $state<string | null>(null);
	/** The word whose delete button was pressed once. */
	let confirming = $state<string | null>(null);
	let timer: ReturnType<typeof setTimeout> | undefined;
	let run = 0;

	function onSearch() {
		clearTimeout(timer);
		timer = setTimeout(() => (query = search.trim()), DELAY_MS);
	}

	async function load(offset: number) {
		const mine = ++run;
		loading = true;
		error = null;
		try {
			const page = await listWords({
				q: query || undefined,
				known: known === 'all' ? undefined : known === 'known',
				limit: PAGE,
				offset
			});
			if (mine !== run) return;
			// One looked up meanwhile moved the others on: what is here already is not listed again.
			const before = offset === 0 ? [] : words;
			const more = page.items.filter((w) => !before.some((b) => b.id === w.id));
			words = [...before, ...more];
			total = page.total;
		} catch (e) {
			if (mine === run) error = errorMessage(e);
		} finally {
			if (mine === run) loading = false;
		}
	}

	$effect(() => {
		void query;
		void known;
		void load(0);
	});

	async function mark(word: Word) {
		try {
			const saved = await setWordKnown(word.id, !word.known);
			words = words.map((w) => (w.id === saved.id ? saved : w));
		} catch (e) {
			error = errorMessage(e);
		}
	}

	async function remove(word: Word) {
		if (confirming !== word.id) {
			confirming = word.id;
			return;
		}
		confirming = null;
		try {
			await deleteWord(word.id);
			words = words.filter((w) => w.id !== word.id);
			total -= 1;
		} catch (e) {
			error = errorMessage(e);
		}
	}

	const exports = $derived([
		{
			id: 'export',
			items: (['csv', 'anki'] as const).map((format) => ({
				id: format,
				label: t(format === 'csv' ? 'common.exportCsv' : 'common.exportAnki'),
				href: wordsExportUrl(format),
				download: true
			}))
		}
	]);
</script>

<svelte:head>
	<title>{t('web.pageTitle.suffix', { page: t('common.words') })}</title>
</svelte:head>

<p><a href={resolve('/journal')}>{t('web.clippings.backJournal')}</a></p>
<h1>{t('common.words')}</h1>

<form class="toolbar" role="search" onsubmit={(e) => e.preventDefault()}>
	<label class="visually-hidden" for="words-search">{t('common.searchWords')}</label>
	<input
		id="words-search"
		type="search"
		autocomplete="off"
		placeholder={t('common.searchWords')}
		bind:value={search}
		oninput={onSearch}
	/>
	<label class="visually-hidden" for="words-known">{t('common.status')}</label>
	<select id="words-known" bind:value={known}>
		<option value="all">{t('common.wordsAll')}</option>
		<option value="unknown">{t('common.wordUnknown')}</option>
		<option value="known">{t('common.wordKnown')}</option>
	</select>
	<Menu label={t('common.export')} sections={exports} end />
</form>

{#if error}<p class="alert" role="alert">{error}</p>{/if}

<ul class="words">
	{#each words as word (word.id)}
		{const href = $derived(wordHref(word))}
		<li class="card" data-testid="word">
			<div class="head">
				<strong lang={word.language}>{word.word}</strong>
				<span class="muted">{word.language}</span>
				{#if word.known}<span class="chip">{t('common.wordKnown')}</span>{/if}
			</div>
			{#if word.sentence}<p class="sentence" lang={word.language}>{word.sentence}</p>{/if}
			<p class="muted meta">
				{#if word.work_title}<span>{word.work_title}</span>{/if}
				<span>{t('common.lookedUpTimes', { count: word.count })}</span>
			</p>
			<div class="actions">
				{#if href}
					<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path -->
					<a class="btn small secondary" {href}>{t('common.openInBook')}</a>
				{/if}
				<button class="btn small secondary" type="button" onclick={() => void mark(word)}>
					{word.known ? t('common.markUnknown') : t('common.markKnown')}
				</button>
				<button
					class="btn small secondary"
					type="button"
					aria-label={t('common.deleteWord', { word: word.word })}
					onclick={() => void remove(word)}
					onblur={() => (confirming = null)}
				>
					{confirming === word.id ? t('common.confirmDelete') : t('common.delete')}
				</button>
			</div>
		</li>
	{/each}
</ul>

{#if loading}
	<p class="muted" role="status">{t('common.loading')}</p>
{:else if words.length === 0 && !error}
	<p class="muted">
		{query || known !== 'all' ? t('common.noWordsMatch') : t('common.noWords')}
	</p>
{:else if words.length < total}
	<button class="btn secondary" type="button" onclick={() => void load(words.length)}>
		{t('common.showMore')}
	</button>
{/if}

<style>
	.toolbar {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: center;
		margin-bottom: 1rem;
	}

	.toolbar input {
		flex: 1;
		min-width: 10rem;
	}

	.words {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.6rem;
	}

	.head {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: baseline;
		font-size: 1.1rem;
	}

	.head .muted,
	.chip {
		font-size: var(--text-sm);
	}

	.sentence {
		margin: 0.35rem 0;
	}

	.meta {
		display: flex;
		flex-wrap: wrap;
		gap: 0.75rem;
		margin: 0 0 0.5rem;
		font-size: var(--text-sm);
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}
</style>
