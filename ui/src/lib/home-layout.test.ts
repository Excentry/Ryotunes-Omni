import { describe, expect, it } from 'vitest';
import { moveItem } from './home-layout';

describe('moveItem', () => {
	it('moves an item one position in either direction without mutating the source', () => {
		const items = ['first', 'middle', 'last'];

		expect(moveItem(items, 1, -1)).toEqual(['middle', 'first', 'last']);
		expect(moveItem(items, 1, 1)).toEqual(['first', 'last', 'middle']);
		expect(items).toEqual(['first', 'middle', 'last']);
	});

	it('leaves the list unchanged when the item cannot move farther', () => {
		const items = ['first', 'last'];

		expect(moveItem(items, 0, -1)).toBe(items);
		expect(moveItem(items, 1, 1)).toBe(items);
	});
});
