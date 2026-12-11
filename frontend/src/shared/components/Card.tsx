import type { CSSProperties, DragEvent, KeyboardEvent, ReactNode } from 'react';
import { classNames } from '@/shared/utils/classNames';
import type { Card as CardType, Rank, Suit } from '@/engine/types';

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

type CourtRank = Extract<Rank, 'Jack' | 'Queen' | 'King'>;

export interface CardProps {
  card: CardType;
  faceDown?: boolean;
  compact?: boolean;
  selected?: boolean;
  draggable?: boolean;
  /** This card is the source of an in-progress drag: leave a faint ghost footprint. */
  dragging?: boolean;
  highlightError?: boolean;
  /** Hide visually but keep layout (e.g. during flying animation) */
  hidden?: boolean;
  /** Number of cards in the pile underneath + including this card, for 3D stack thickness. */
  stackCount?: number;
  /** Triggers 3D flip-in entrance animation (used for newly drawn staged_hand). */
  revealAnim?: boolean;
  /** Accessible name override (face-down cards have no visible identity). */
  label?: string;
  onClick?: () => void;
  onDragStart?: (e: DragEvent<HTMLDivElement>) => void;
}

/** Buckets a pile size into 0..4 layers of visible card-edge thickness. */
function stackDepth(count: number | undefined): number {
  if (count === undefined || count <= 1) return 0;
  if (count <= 5) return 1;
  if (count <= 14) return 2;
  if (count <= 25) return 3;
  return 4;
}

function isCourt(rank: Rank): rank is CourtRank {
  return rank === 'Jack' || rank === 'Queen' || rank === 'King';
}

/* Suit glyphs are drawn as SVG so they never fall back to colour emoji on mobile platforms. */
const SUIT_SHAPES: Record<Suit, ReactNode> = {
  Hearts: (
    <path d="M12 21.2C12 21.2 2.4 14.7 2.4 8.4 2.4 5.4 4.7 3 7.6 3c1.9 0 3.5 1.1 4.4 2.7C12.9 4.1 14.5 3 16.4 3c2.9 0 5.2 2.4 5.2 5.4 0 6.3-9.6 12.8-9.6 12.8Z" />
  ),
  Diamonds: <path d="M12 1.6C14.2 5.4 16.9 8.9 20.2 12 16.9 15.1 14.2 18.6 12 22.4 9.8 18.6 7.1 15.1 3.8 12 7.1 8.9 9.8 5.4 12 1.6Z" />,
  Spades: (
    <path d="M12 1.8C12 1.8 2.6 8.6 2.6 14c0 2.8 2.1 4.9 4.8 4.9 1.7 0 3.1-.8 3.9-2L10.1 22.2h3.8l-1.2-5.3c.8 1.2 2.2 2 3.9 2 2.7 0 4.8-2.1 4.8-4.9 0-5.4-9.4-12.2-9.4-12.2Z" />
  ),
  Clubs: (
    <>
      <circle cx="12" cy="6.9" r="4.6" />
      <circle cx="6.6" cy="13.9" r="4.6" />
      <circle cx="17.4" cy="13.9" r="4.6" />
      <path d="M10.8 11.5h2.4l.9 10.7H9.9l.9-10.7Z" />
    </>
  ),
};

function SuitIcon({ suit, className }: { suit: Suit; className: string }) {
  return (
    <svg className={className} viewBox="0 0 24 24" fill="currentColor" aria-hidden focusable="false">
      {SUIT_SHAPES[suit]}
    </svg>
  );
}

/* Court motifs: K imperial crown, Q diadem, J fleur-de-lis. Drawn in a 24x16 box above the pip. */
const COURT_MOTIFS: Record<CourtRank, ReactNode> = {
  King: (
    <>
      <path d="M3 13.2 2 4.6l5.4 4.1L12 2.2l4.6 6.5L22 4.6l-1 8.6Z" />
      <rect x="3" y="13.6" width="18" height="2" rx="0.6" />
      <circle cx="2" cy="3.6" r="1.3" />
      <circle cx="12" cy="1.4" r="1.3" />
      <circle cx="22" cy="3.6" r="1.3" />
      <path className="court-gem" d="M12 8.4l1.5 2.1-1.5 2.1-1.5-2.1Z" />
    </>
  ),
  Queen: (
    <>
      <path d="M2.5 14.6c3-2 6-2.9 9.5-2.9s6.5.9 9.5 2.9l-.6 1.2c-2.8-1.6-5.7-2.3-8.9-2.3s-6.1.7-8.9 2.3Z" />
      <path d="M4.4 12.6 5.6 7.4l2 4.1Zm15.2 0-1.2-5.2-2 4.1ZM9 11.3l1-5.6 1.2 5.4Zm6 0-1-5.6-1.2 5.4Z" />
      <path d="M12 1.6l2.2 3.4L12 8.6 9.8 5Z" />
      <circle cx="5.6" cy="6.6" r="1" />
      <circle cx="18.4" cy="6.6" r="1" />
      <circle className="court-gem" cx="12" cy="5.1" r="1" />
    </>
  ),
  Jack: (
    <>
      <path d="M12 .8c-2.4 2.6-2.9 5.6-.9 9.8h1.8c2-4.2 1.5-7.2-.9-9.8Z" />
      <path d="M10.2 10.6C7.4 10 5.2 8.4 5.3 6c1.9-.4 3.9.8 4.9 3Zm3.6 0c2.8-.6 5-2.2 4.9-4.6-1.9-.4-3.9.8-4.9 3Z" />
      <rect x="6.6" y="10.8" width="10.8" height="1.8" rx="0.6" />
      <path d="M10.6 12.8 12 15.8l1.4-3Z" />
      <path d="M4 12c1.3-.1 2.4.4 3.2 1.4L6.4 14C5.8 13.2 5 12.9 4 13Zm16 0c-1.3-.1-2.4.4-3.2 1.4l.8.6c.6-.8 1.4-1.1 2.4-1Z" />
    </>
  ),
};

function CourtFace({ rank, suit }: { rank: CourtRank; suit: Suit }) {
  return (
    <div className="card-cartouche">
      <span className="card-cartouche-watermark">{RANK_SYMBOLS[rank]}</span>
      <svg className="card-court-motif" viewBox="0 0 24 16" aria-hidden focusable="false">
        {COURT_MOTIFS[rank]}
      </svg>
      <SuitIcon suit={suit} className="card-court-pip" />
    </div>
  );
}

function AceFace({ suit }: { suit: Suit }) {
  return (
    <div className="card-ace-medallion">
      <svg className="card-ace-ring" viewBox="0 0 40 40" aria-hidden focusable="false">
        <circle cx="20" cy="20" r="17" fill="none" strokeWidth="1.2" />
        <circle cx="20" cy="20" r="14.6" fill="none" strokeWidth="0.5" strokeDasharray="1.2 1.6" />
        <path d="M20 0.6l1.4 2.2-1.4 2.2-1.4-2.2ZM20 35l1.4 2.2-1.4 2.2-1.4-2.2ZM0.6 20l2.2-1.4 2.2 1.4-2.2 1.4ZM35 20l2.2-1.4 2.2 1.4-2.2 1.4Z" />
      </svg>
      <SuitIcon suit={suit} className="card-ace-pip" />
    </div>
  );
}

function CardFaceCenter({ card }: { card: CardType }) {
  if (card.rank === 'Ace') return <AceFace suit={card.suit} />;
  if (isCourt(card.rank)) return <CourtFace rank={card.rank} suit={card.suit} />;
  return <SuitIcon suit={card.suit} className="card-center-pip" />;
}

function CardCorner({ card, position }: { card: CardType; position: 'tl' | 'br' }) {
  return (
    <span className={`card-corner card-corner-${position}`}>
      <span className="card-corner-rank">{RANK_SYMBOLS[card.rank]}</span>
      <SuitIcon suit={card.suit} className="card-corner-pip" />
    </span>
  );
}

/** Ornate back: 8-point Levantine star medallion inside a gold filigree frame. */
function CardBack() {
  return (
    <div className="game-card-back">
      <div className="card-back-panel">
        <svg className="card-back-medallion" viewBox="0 0 40 40" aria-hidden focusable="false">
          <circle cx="20" cy="20" r="17.5" fill="none" strokeWidth="0.8" />
          <circle cx="20" cy="20" r="15.6" fill="none" strokeWidth="0.4" strokeDasharray="0.9 1.3" />
          <g className="card-back-star">
            <rect x="9.5" y="9.5" width="21" height="21" />
            <rect x="9.5" y="9.5" width="21" height="21" transform="rotate(45 20 20)" />
          </g>
          <circle className="card-back-core" cx="20" cy="20" r="5.2" />
          <circle cx="20" cy="20" r="2.2" />
        </svg>
      </div>
    </div>
  );
}

export function Card({
  card,
  faceDown,
  compact,
  selected,
  draggable,
  dragging,
  highlightError,
  hidden,
  stackCount,
  revealAnim,
  label,
  onClick,
  onDragStart,
}: CardProps) {
  const hiddenStyle: CSSProperties | undefined = hidden ? { visibility: 'hidden' } : undefined;
  const depth = stackDepth(stackCount);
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
          revealAnim && 'game-card-reveal',
        )}
        style={hiddenStyle}
        aria-label={label ?? 'Face-down card'}
        data-deck-back={Math.abs(card.deck_id) % 2}
        data-stack-depth={depth}
        {...interactiveProps}
      >
        <CardBack />
      </div>
    );
  }

  const isRed = card.suit === 'Hearts' || card.suit === 'Diamonds';
  const faceKind = card.rank === 'Ace' ? 'ace' : isCourt(card.rank) ? 'court' : 'pip';

  return (
    <div
      className={classNames(
        'game-card game-card-face',
        isRed ? 'game-card-red' : 'game-card-black',
        compact && 'game-card-compact',
        (onClick || draggable) && 'game-card-clickable',
        selected && 'game-card-selected',
        draggable && 'game-card-draggable',
        dragging && 'game-card-dragging',
        highlightError && 'game-card-tonj-highlight',
        revealAnim && 'game-card-reveal',
      )}
      style={hiddenStyle}
      aria-label={label ?? `${card.rank} of ${card.suit}`}
      data-suit={card.suit}
      data-rank={card.rank}
      data-deck={card.deck_id}
      data-face={faceKind}
      data-stack-depth={depth}
      draggable={draggable}
      onDragStart={onDragStart}
      {...interactiveProps}
    >
      <div className="game-card-inner" aria-hidden>
        <CardCorner card={card} position="tl" />
        <div className="card-center">
          <CardFaceCenter card={card} />
        </div>
        <CardCorner card={card} position="br" />
      </div>
    </div>
  );
}
