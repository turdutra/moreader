// The long groups of the Filter dialog are folded (ADR 0036): the few used most, and everything
// ticked. Pure.

/** How many choices a folded group shows. */
export const FEW = 3;

export interface Row<K> {
	key: K;
	name: string;
	/** How many books have it. */
	count: number;
}

/**
 * What a folded group shows: the ones this reader filters by most often, then those of most books,
 * `few` of them, and whatever is in `kept` (ticked).
 */
export function folded<K extends string | number, R extends Row<K>>(
	rows: readonly R[],
	uses: Readonly<Record<string, number>>,
	kept: readonly K[],
	few: number = FEW
): R[] {
	const used = (row: R) => uses[String(row.key)] ?? 0;
	return [...rows]
		.sort((a, b) => used(b) - used(a) || b.count - a.count || a.name.localeCompare(b.name))
		.filter((row, i) => i < few || kept.includes(row.key));
}

export function byName<R extends { name: string }>(rows: readonly R[]): R[] {
	return [...rows].sort((a, b) => a.name.localeCompare(b.name));
}
