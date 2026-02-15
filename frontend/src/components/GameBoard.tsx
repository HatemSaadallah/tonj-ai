import { useState } from 'react';
import type { Card as CardType, GameState } from '../game-types';
import { Card } from './Card';
import { moveDraw, moveDiscardToFire, movePlay, moveTonjInterrupt, zoneFoundation, zoneHouse } from '../moves';
import { canDraw, canDiscard, getLegalMoves } from '../legal-moves';

interface GameBoardProps {
  state: GameState;
  myIndex: number;
  connected: boolean;
  onMove: (payload: unknown) => void;
  onResign: () => void;
}

function cardEq(a: CardType, b: CardType): boolean {
  return a.suit === b.suit && a.rank === b.rank && a.deck_id === b.deck_id;
}

export function GameBoard({ state, myIndex, connected, onMove, onResign }: GameBoardProps) {
  const [selectedCard, setSelectedCard] = useState<CardType | null>(null);
  const legalMoves = getLegalMoves(state, myIndex);

  const me = state.players[myIndex];
  const opponent = state.players[1 - myIndex];
  const isMyTurn = state.turn_player === myIndex;
  const canIDraw = canDraw(state, myIndex);
  const canIDiscard = canDiscard(state, myIndex);

  const findPlayForCard = (card: CardType) =>
    legalMoves.find((m) => (m.type === 'play' || m.type === 'tonj') && m.card && cardEq(m.card, card));

  const handleCardClick = (card: CardType) => {
    const play = findPlayForCard(card);
    if (play?.target) {
      const target =
        play.target.type === 'foundation'
          ? zoneFoundation(play.target.index)
          : zoneHouse(myIndex, play.target.index);
      if (play.type === 'tonj') {
        onMove(moveTonjInterrupt(card, target));
      } else {
        onMove(movePlay(card, target));
      }
      setSelectedCard(null);
    } else if (play?.type === 'discard' && play.card && cardEq(play.card, card)) {
      onMove(moveDiscardToFire(card));
      setSelectedCard(null);
    } else {
      setSelectedCard(selectedCard && cardEq(selectedCard, card) ? null : card);
    }
  };

  const handleFoundationClick = (index: number) => {
    if (!selectedCard) return;
    const play = legalMoves.find(
      (m) =>
        (m.type === 'play' || m.type === 'tonj') &&
        m.card &&
        cardEq(m.card, selectedCard) &&
        m.target?.type === 'foundation' &&
        m.target.index === index
    );
    if (play) {
      const target = zoneFoundation(index);
      if (play.type === 'tonj') {
        onMove(moveTonjInterrupt(selectedCard, target));
      } else {
        onMove(movePlay(selectedCard, target));
      }
      setSelectedCard(null);
    }
  };

  const handleHouseClick = (index: number) => {
    if (!selectedCard) return;
    const play = legalMoves.find(
      (m) =>
        (m.type === 'play' || m.type === 'tonj') &&
        m.card &&
        cardEq(m.card, selectedCard) &&
        m.target?.type === 'house' &&
        m.target.index === index
    );
    if (play) {
      const target = zoneHouse(myIndex, index);
      if (play.type === 'tonj') {
        onMove(moveTonjInterrupt(selectedCard, target));
      } else {
        onMove(movePlay(selectedCard, target));
      }
      setSelectedCard(null);
    }
  };

  const opponentName = opponent?.id?.startsWith('AI ') ? opponent.id : 'Opponent';

  return (
    <div className="game-board">
      <div className="game-table">
        {/* Opponent area (top) */}
        <div className="game-player-area game-opponent">
          <div className="game-player-label">
            {opponentName}
            {!isMyTurn && state.status === 'InProgress' && (
              <span className="game-turn-badge">Their turn</span>
            )}
          </div>
          <div className="game-stock-row">
            <div className="game-stack">
              {opponent?.stock.slice(0, 3).map((_, i) => (
                <Card key={i} card={{ suit: 'Spades', rank: 'Ace', deck_id: 1 }} faceDown compact />
              ))}
            </div>
          </div>
          <div className="game-houses-row">
            {[0, 1, 2, 3].map((i) => (
              <div
                key={i}
                className="game-pile game-house"
                onClick={() => {}}
              >
                {opponent?.houses[i]?.length ? (
                  <Card
                    card={opponent.houses[i][opponent.houses[i].length - 1]}
                    compact
                  />
                ) : (
                  <div className="game-pile-empty" />
                )}
              </div>
            ))}
          </div>
          <div className="game-fire-row">
            <div className="game-pile game-fire">
              {opponent?.fire?.length ? (
                <Card
                  card={opponent.fire[opponent.fire.length - 1]}
                  compact
                />
              ) : (
                <div className="game-pile-empty game-fire-empty" />
              )}
            </div>
          </div>
          <div className="game-hand-count">
            {opponent?.hand?.length ?? 0} in hand
          </div>
        </div>

        {/* Center: foundations */}
        <div className="game-center">
          <div className="game-foundations">
            {state.foundations.map((f, i) => (
              <div
                key={i}
                className={`game-pile game-foundation ${selectedCard ? 'game-pile-droppable' : ''}`}
                onClick={() => handleFoundationClick(i)}
              >
                {f.cards.length > 0 ? (
                  <Card card={f.cards[f.cards.length - 1]} compact />
                ) : (
                  <div className="game-pile-empty game-foundation-empty">
                    <span>A</span>
                  </div>
                )}
              </div>
            ))}
          </div>
        </div>

        {/* My area (bottom) */}
        <div className="game-player-area game-me">
          <div className="game-player-label">
            You
            {isMyTurn && state.status === 'InProgress' && (
              <span className="game-turn-badge game-turn-mine">
                {state.phase === 'Draw' ? 'Draw a card' : state.phase === 'Play' ? 'Play or discard' : 'Discard'}
              </span>
            )}
          </div>
          <div className="game-stock-row">
            <div
              className={`game-stack game-stock ${canIDraw ? 'game-stock-clickable' : ''}`}
              onClick={canIDraw ? () => onMove(moveDraw()) : undefined}
            >
              {me?.stock.slice(0, 3).map((_, i) => (
                <Card key={i} card={{ suit: 'Spades', rank: 'Ace', deck_id: 0 }} faceDown compact />
              ))}
            </div>
          </div>
          <div className="game-houses-row">
            {[0, 1, 2, 3].map((i) => (
              <div
                key={i}
                className={`game-pile game-house ${selectedCard ? 'game-pile-droppable' : ''}`}
                onClick={() => handleHouseClick(i)}
              >
                {me?.houses[i]?.length ? (
                  <Card
                    card={me.houses[i][me.houses[i].length - 1]}
                    compact
                  />
                ) : (
                  <div className="game-pile-empty" />
                )}
              </div>
            ))}
          </div>
          <div className="game-fire-row">
            <div className="game-pile game-fire">
              {me?.fire?.length ? (
                <Card card={me.fire[me.fire.length - 1]} compact />
              ) : (
                <div className="game-pile-empty game-fire-empty" />
              )}
            </div>
          </div>
          <div className="game-hand">
            {me?.hand.map((card, i) => {
              const play = findPlayForCard(card);
              const canPlay = !!play;
              const selected = selectedCard && cardEq(selectedCard, card);
              return (
                <Card
                  key={i}
                  card={card}
                  compact
                  selected={selected ?? false}
                  onClick={canPlay ? () => handleCardClick(card) : undefined}
                />
              );
            })}
          </div>
        </div>
      </div>

      {/* Action bar */}
      <div className="game-actions">
        {canIDraw && (
          <button
            className="game-btn game-btn-draw"
            onClick={() => onMove(moveDraw())}
          >
            Draw
          </button>
        )}
        {canIDiscard && !selectedCard && (
          <button
            className="game-btn game-btn-discard"
            onClick={() => me?.hand[0] && onMove(moveDiscardToFire(me.hand[0]))}
          >
            Discard to Fire
          </button>
        )}
        {state.status === 'InProgress' && (
          <button
            className="game-btn game-btn-resign"
            onClick={onResign}
          >
            Resign
          </button>
        )}
        {!connected && (
          <span className="game-disconnected">Connecting...</span>
        )}
      </div>
    </div>
  );
}
