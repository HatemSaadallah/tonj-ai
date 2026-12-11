import type { DragEvent, KeyboardEvent } from 'react';
import type { Card as CardType, Rank, Suit } from '../game-types';

const SUIT_SYMBOLS: Record<Suit, string> = {
  Spades: '♠',
  Hearts: '♥',
  Diamonds: '♦',
  Clubs: '♣',
};

const RANK_SYMBOLS: Record<Rank, string> = {
  Ace: 'A',
  Two: '2',
  Three: '3',
  Four: '4',
  Five: '5',
  Six: '6',
  Seven: '7',
  Eight: '8',
  Nine: '9',
  Ten: '10',
  Jack: 'J',
  Queen: 'Q',
  King: 'K',
};

interface CardProps {
  card: CardType;
  faceDown?: boolean;
  compact?: boolean;
  selected?: boolean;
  draggable?: boolean;
  highlightError?: boolean;
  /** Hide visually but keep layout (e.g. during flying animation) */
  hidden?: boolean;
  /** Accessible name override (face-down cards have no visible identity). */
  label?: string;
  onClick?: () => void;
  onDragStart?: (e: DragEvent<HTMLDivElement>) => void;
}

function classNames(...names: (string | false | undefined)[]): string {
  return names.filter(Boolean).join(' ');
}

export function Card({
  card,
  faceDown,
  compact,
  selected,
  draggable,
  highlightError,
  hidden,
  label,
  onClick,
  onDragStart,
}: CardProps) {
  const hiddenStyle = hidden ? { visibility: 'hidden' as const } : undefined;
  const handleKeyDown = onClick
    ? (e: KeyboardEvent<HTMLDivElement>) => {
        if (e.key !== 'Enter' && e.key !== ' ') return;
        e.preventDefault();
        onClick();
      }
    : undefined;
  const interactiveProps = onClick
    ? { role: 'button' as const, tabIndex: 0, onClick, onKeyDown: handleKeyDown, 'aria-pressed': selected ?? false }
    : {};

  if (faceDown) {
    return (
      <div
        className={classNames(
          'game-card game-card-facedown',
          compact && 'game-card-compact',
          onClick && 'game-card-clickable',
          selected && 'game-card-selected',
          highlightError && 'game-card-tonj-highlight',
        )}
        style={hiddenStyle}
        aria-label={label ?? 'Face-down card'}
        {...interactiveProps}
      >
        <div className="game-card-back" />
      </div>
    );
  }

  const isRed = card.suit === 'Hearts' || card.suit === 'Diamonds';
  const colorClass = isRed ? 'text-red-600' : 'text-slate-800';

  return (
    <div
      className={classNames(
        'game-card',
        compact && 'game-card-compact',
        (onClick || draggable) && 'game-card-clickable',
        selected && 'game-card-selected',
        draggable && 'game-card-draggable',
        highlightError && 'game-card-tonj-highlight',
      )}
      style={hiddenStyle}
      aria-label={label ?? `${card.rank} of ${card.suit}`}
      data-suit={card.suit}
      data-rank={card.rank}
      data-deck={card.deck_id}
      draggable={draggable}
      onDragStart={onDragStart}
      {...interactiveProps}
    >
      <div className="game-card-inner" aria-hidden>
        <span className={`game-card-rank ${colorClass}`}>{RANK_SYMBOLS[card.rank]}</span>
        <span className={`game-card-suit ${colorClass}`}>{SUIT_SYMBOLS[card.suit]}</span>
      </div>
    </div>
  );
}
