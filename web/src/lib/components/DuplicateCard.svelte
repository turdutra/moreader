<script lang="ts">
	// One group of books that may be one (ADR 0039, 12): the copies side by side, and what an
	// admin can do about them. The page does it.
	import { resolve } from '$app/paths';
	import type { DuplicateGroup, DuplicateWork } from '../api/duplicates';
	import { columns, reasonText } from '../duplicates';
	import { t } from '../i18n/index.svelte';
	import Cover from './Cover.svelte';

	interface Props {
		group: DuplicateGroup;
		busy: boolean;
		onmerge: (group: DuplicateGroup) => void;
		/** Delete the book, or only `item` of it. */
		ondelete: (work: DuplicateWork, item?: number) => void;
		onapart: (group: DuplicateGroup) => void;
	}

	let { group, busy, onmerge, ondelete, onapart }: Props = $props();

	const single = $derived(group.works.length === 1);
	const heading = $derived(`${reasonText(group)}: ${group.works[0]?.title ?? ''}`);
</script>

<section class="card group" aria-label={heading} data-testid="duplicate-group">
	<h2>{reasonText(group)}</h2>
	{#if group.formats_differ}<p class="muted">{t('web.duplicates.formatsDiffer')}</p>{/if}

	<div class="copies">
		{#each columns(group) as column (column.work.id)}
			<article aria-label={column.work.title}>
				<div class="head">
					<div class="cover">
						<Cover
							workId={column.work.id}
							title={column.work.title}
							hasCover={Boolean(column.work.cover_url)}
						/>
					</div>
					<h3>
						<a href={resolve('/works/[id]', { id: String(column.work.id) })}>{column.work.title}</a>
					</h3>
				</div>
				{@render facts(column.facts)}
				{#each column.items as { item, facts: rows } (item.id)}
					<div class="item">
						{@render facts(rows)}
						{#if item.missing}<p class="muted">{t('common.missingCapital')}</p>{/if}
						{#if item.same_file !== null && item.same_file !== undefined}
							<p class="same">{t('web.duplicates.sameAsOther')}</p>
							{#if single && item.deletable}
								<button
									class="btn secondary small"
									type="button"
									disabled={busy}
									onclick={() => ondelete(column.work, item.id)}
								>
									{t('web.duplicates.deleteCopy')}<span class="visually-hidden"> {item.path}</span>
								</button>
							{/if}
						{/if}
					</div>
				{/each}
				{#if !single && column.work.items.some((i) => i.deletable)}
					<button
						class="btn secondary small"
						type="button"
						disabled={busy}
						onclick={() => ondelete(column.work)}
					>
						{t('web.duplicates.deleteCopy')}<span class="visually-hidden">
							{column.work.title}
						</span>
					</button>
				{/if}
			</article>
		{/each}
	</div>

	<div class="row">
		{#if !single}
			<button class="btn small" type="button" disabled={busy} onclick={() => onmerge(group)}>
				{t('web.duplicates.merge')}
			</button>
		{/if}
		<button
			class="btn secondary small"
			type="button"
			disabled={busy}
			onclick={() => onapart(group)}
		>
			{t('web.duplicates.apart')}
		</button>
	</div>
</section>

{#snippet facts(rows: import('../duplicates').Fact[])}
	<dl>
		{#each rows as fact (fact.label)}
			<div class={{ differs: fact.differs }}>
				<dt>{t(fact.label as 'common.title')}</dt>
				<dd>
					{fact.value}
					{#if fact.differs}<span class="visually-hidden">{t('web.duplicates.differs')}</span>{/if}
				</dd>
			</div>
		{/each}
	</dl>
{/snippet}

<style>
	.group {
		display: grid;
		gap: 0.75rem;
		margin-bottom: 1rem;
	}

	h2,
	h3,
	p,
	dl,
	dd {
		margin: 0;
	}

	h2 {
		font-size: var(--text-lg);
	}

	h3 {
		font-size: 1rem;
		overflow-wrap: anywhere;
	}

	.copies {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(16rem, 100%), 1fr));
		gap: 0.75rem;
	}

	article {
		display: grid;
		gap: 0.6rem;
		align-content: start;
		justify-items: start;
		min-width: 0;
		padding: 0.75rem;
		border: 1px solid var(--border);
		border-radius: var(--radius);
	}

	.head {
		display: flex;
		gap: 0.75rem;
		align-items: flex-start;
	}

	.cover {
		width: 4.5rem;
		flex: none;
	}

	.item {
		display: grid;
		gap: 0.4rem;
		justify-items: start;
		justify-self: stretch;
		padding-top: 0.6rem;
		border-top: 1px solid var(--border);
	}

	dl {
		display: grid;
		gap: 0.15rem;
		justify-self: stretch;
		font-size: 0.85rem;
	}

	dl div {
		display: grid;
		grid-template-columns: 6.5rem minmax(0, 1fr);
		gap: 0.5rem;
		padding: 0 0.25rem;
		border-left: 3px solid transparent;
	}

	dl div.differs {
		border-left-color: var(--accent);
		font-weight: 600;
	}

	dt {
		color: var(--muted);
		font-weight: 400;
	}

	dd {
		overflow-wrap: anywhere;
	}

	.same {
		font-size: 0.85rem;
	}

	.row {
		flex-wrap: wrap;
	}
</style>
