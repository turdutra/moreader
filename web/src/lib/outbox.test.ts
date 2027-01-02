import { describe, expect, it } from 'vitest';
import { Outbox } from './outbox';

function setup(results: (number | null)[] = []) {
	const sent: string[] = [];
	const left: string[] = [];
	const who = { id: 1 as number | null };
	const outbox = new Outbox<string>(
		async (itemId, body) => {
			sent.push(`${itemId}:${body}`);
			const status = results.shift() ?? null;
			if (status !== null) throw Object.assign(new Error('no'), { status });
		},
		(itemId, body) => void left.push(`${itemId}:${body}`),
		() => who.id
	);
	return { outbox, sent, left, who };
}

const settle = () => new Promise((r) => setTimeout(r, 0));

describe('the outbox of reading and listening time', () => {
	it('keeps the order, and what could not be sent', async () => {
		const { outbox, sent } = setup([0]);
		outbox.push(5, 'a');
		await settle();
		outbox.push(6, 'b');
		await settle();
		expect(sent).toEqual(['5:a', '5:a', '6:b']);
	});

	it('drops what the server refuses, and goes on', async () => {
		const { outbox, sent } = setup([404]);
		outbox.push(5, 'a');
		outbox.push(6, 'b');
		await settle();
		await outbox.drain();
		expect(sent).toEqual(['5:a', '6:b']);
	});

	it('never sends the time of one person for the next one who signs in', async () => {
		const { outbox, sent, left, who } = setup([0]);
		outbox.push(5, 'of the first');
		await settle();
		who.id = null;
		await outbox.drain();
		outbox.leave();
		expect(left).toEqual([]);
		who.id = 2;
		outbox.push(6, 'of the second');
		await settle();
		expect(sent).toEqual(['5:of the first', '6:of the second']);
	});

	it('keeps it for the same person after a session that ended', async () => {
		const { outbox, sent, who } = setup([401]);
		outbox.push(5, 'a');
		await settle();
		who.id = null;
		await outbox.drain();
		who.id = 1;
		await outbox.drain();
		expect(sent).toEqual(['5:a', '5:a']);
	});

	it('sends all of it when the page closes', async () => {
		const { outbox, left } = setup([0, 0]);
		outbox.push(5, 'a');
		await settle();
		outbox.push(6, 'b');
		await settle();
		outbox.leave();
		expect(left).toEqual(['5:a', '6:b']);
	});
});
