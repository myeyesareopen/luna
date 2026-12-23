type Bounds = Pick<DOMRect, 'left' | 'top' | 'right' | 'bottom'>;

// getBoundingClientRect includes the part hidden by the scroll container.
// Clip the shadow as well as the card so it can't expose the native frame.
export function visibleCardRect(card: Bounds, top: number, bottom: number) {
  const y1 = Math.max(top, card.top - 6);
  const y2 = Math.min(bottom, card.bottom + 8);
  if (y1 >= y2 || card.left >= card.right) return null;
  return [card.left - 6, y1, card.right + 6, y2];
}
