import type { Card as CardType } from '../game-types';
import type { DragEvent } from 'react';

const SUIT_SYMBOLS: Record<string, string> = {
  Spades: '♠',
  Hearts: '♥',
  Diamonds: '♦',
  Clubs: '♣',
};

const RANK_SYMBOLS: Record<string, string> = {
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
  onClick?: () => void;
  onDragStart?: (e: DragEvent<HTMLDivElement>) => void;
}

export function Card({ card, faceDown, compact, selected, draggable, highlightError, hidden, onClick, onDragStart }: CardProps) {
  const hiddenStyle = hidden ? { visibility: 'hidden' as const } : undefined;
  if (faceDown) {
    return (
      <div
        className={`game-card game-card-facedown ${compact ? 'game-card-compact' : ''} ${onClick ? 'game-card-clickable' : ''} ${selected ? 'game-card-selected' : ''} ${highlightError ? 'game-card-tonj-highlight' : ''}`}
        style={hiddenStyle}
        onClick={onClick}
        role={onClick ? 'button' : undefined}
      >
        <div className="game-card-back" />
      </div>
    );
  }

  const isRed = card.suit === 'Hearts' || card.suit === 'Diamonds';

  return (
    <div
      className={`game-card ${compact ? 'game-card-compact' : ''} ${onClick || draggable ? 'game-card-clickable' : ''} ${selected ? 'game-card-selected' : ''} ${draggable ? 'game-card-draggable' : ''} ${highlightError ? 'game-card-tonj-highlight' : ''}`}
      style={hiddenStyle}
      onClick={onClick}
      role={onClick ? 'button' : undefined}
      data-suit={card.suit}
      data-rank={card.rank}
      data-deck={card.deck_id}
      draggable={draggable}
      onDragStart={onDragStart}
    >
      <div className="game-card-inner">
        <span className={`game-card-rank ${isRed ? 'text-red-600' : 'text-slate-800'}`}>
          {RANK_SYMBOLS[card.rank]}
        </span>
        <span className={`game-card-suit ${isRed ? 'text-red-600' : 'text-slate-800'}`}>
          {SUIT_SYMBOLS[card.suit]}
        </span>
      </div>
    </div>
  );
}
