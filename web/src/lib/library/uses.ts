// How often this reader filtered by a shelf or genre on this device (ADR 0036): a small count that
// decides which are offered first. Pure (storage is passed in).

export type UseKind = 'shelf' | 'genre';
export type Uses = Record<string, number>;

/** The most names counted per kind. */
const MAX_KEPT = 60;

const key = (userId: number, kind: UseKind) => `moreader.library.uses.${kind}.${userId}`;

export function readUses(storage: Storage | null, userId: number, kind: UseKind): Uses {
	try {
		const saved: unknown = JSON.parse(storage?.getItem(key(userId, kind)) ?? '{}');
		if (typeof saved !== 'object' || saved === null) return {};
		return Object.fromEntries(
			Object.entries(saved).filter((e): e is [string, number] => typeof e[1] === 'number')
		);
	} catch {
		return {};
	}
}

/** These were chosen once more. The least used are forgotten when there are many. */
export function noteUses(
	storage: Storage | null,
	userId: number,
	kind: UseKind,
	chosen: readonly (string | number)[]
): void {
	if (chosen.length === 0) return;
	const uses = readUses(storage, userId, kind);
	for (const name of chosen) uses[String(name)] = (uses[String(name)] ?? 0) + 1;
	const kept = Object.entries(uses)
		.sort((a, b) => b[1] - a[1])
		.slice(0, MAX_KEPT);
	try {
		storage?.setItem(key(userId, kind), JSON.stringify(Object.fromEntries(kept)));
	} catch {
		// not remembered
	}
}

/** What is in `after` and was not in `before`. */
export const added = <T>(before: readonly T[], after: readonly T[]): T[] =>
	after.filter((v) => !before.includes(v));
