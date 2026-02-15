import { useState } from 'react';
import type { Card as CardType, GameState } from '../game-types';
import { Card } from './Card';
import {
  moveDrawFromHand,
  moveDiscardToWaste,
  movePlay,
  moveTonjInterrupt,
  zoneFoundation,
  zoneHouse,
  zoneOpponentReserve,
  zoneOpponentWaste,
} from '../moves';
import {
  canDrawFromHand,
  canDiscard,
  getLegalMoves,
} from '../legal-moves';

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
  const canIDraw = canDrawFromHand(state, myIndex);
  const canIDiscard = canDiscard(state, myIndex);

  const findPlayForCard = (card: CardType) =>
    legalMoves.find(
      (m) =>
        (m.type === 'play' || m.type === 'tonj') &&
        m.card &&
        cardEq(m.card, card)
    );

  const toZoneTarget = (
    t:
      | { type: 'foundation'; index: number }
      | { type: 'house'; index: number }
      | { type: 'opponentReserve' | 'opponentWaste'; player: number }
  ) => {
    if (t.type === 'foundation') return zoneFoundation(t.index);
    if (t.type === 'house') return zoneHouse(t.index);
    if (t.type === 'opponentReserve') return zoneOpponentReserve(t.player);
    return zoneOpponentWaste(t.player);
  };

  const handleCardClick = (card: CardType) => {
    const play = findPlayForCard(card);
    if (play?.target) {
      const target = toZoneTarget(play.target);
      if (play.type === 'tonj') {
        onMove(moveTonjInterrupt(card, target));
      } else {
        onMove(movePlay(card, target));
      }
      setSelectedCard(null);
    } else if (play?.type === 'discard' && play.card && cardEq(play.card, card)) {
      onMove(moveDiscardToWaste(card));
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
    if (play?.target) {
      const target = toZoneTarget(play.target);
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
    if (play?.target) {
      const target = toZoneTarget(play.target);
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
        {/* Opponent area */}
        <div className="game-player-area game-opponent">
          <div className="game-player-label">
            {opponentName}
            {!isMyTurn && state.status === 'InProgress' && (
              <span className="game-turn-badge">Their turn</span>
            )}
          </div>
          <div className="game-piles-row">
            <div className="game-pile game-reserve">
              {opponent?.reserve?.length ? (
                <Card
                  card={opponent.reserve[opponent.reserve.length - 1]}
                  compact
                />
              ) : (
                <div className="game-pile-empty" />
              )}
            </div>
            <div className="game-pile game-waste">
              {opponent?.waste?.length ? (
                <Card
                  card={opponent.waste[opponent.waste.length - 1]}
                  compact
                />
              ) : (
                <div className="game-pile-empty" />
              )}
            </div>
          </div>
          <div className="game-counts">
            Reserve: {opponent?.reserve?.length ?? 0} | Hand: {opponent?.hand?.length ?? 0} | Waste: {opponent?.waste?.length ?? 0}
          </div>
        </div>

        {/* Center: foundations (4 left + 4 right), houses 2x4 in middle */}
        <div className="game-center">
          <div className="game-center-layout">
            {/* Left: foundations 0–3 stacked vertically */}
            <div className="game-foundations-col">
              {state.foundations?.slice(0, 4).map((f, i) => (
                <div
                  key={`f-${i}`}
                  className={`game-pile game-foundation ${selectedCard ? 'game-pile-droppable' : ''}`}
                  onClick={() => handleFoundationClick(i)}
                >
                  {f?.cards?.length ? (
                    <Card card={f.cards[f.cards.length - 1]} compact />
                  ) : (
                    <div className="game-pile-empty game-foundation-empty">
                      <span>A</span>
                    </div>
                  )}
                </div>
              ))}
            </div>
            {/* Center: 2x4 houses grid */}
            <div className="game-center-2x4">
              {[0, 1, 2, 3, 4, 5, 6, 7].map((i) => (
                <div
                  key={`h-${i}`}
                  className={`game-pile game-house ${selectedCard ? 'game-pile-droppable' : ''}`}
                  onClick={() => handleHouseClick(i)}
                >
                  {state.houses?.[i]?.length ? (
                    <Card card={state.houses[i][state.houses[i].length - 1]} compact />
                  ) : (
                    <div className="game-pile-empty" />
                  )}
                </div>
              ))}
            </div>
            {/* Right: foundations 4–7 stacked vertically */}
            <div className="game-foundations-col">
              {state.foundations?.slice(4, 8).map((f, i) => (
                <div
                  key={`f-${i + 4}`}
                  className={`game-pile game-foundation ${selectedCard ? 'game-pile-droppable' : ''}`}
                  onClick={() => handleFoundationClick(i + 4)}
                >
                  {f?.cards?.length ? (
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
        </div>

        {/* My area */}
        <div className="game-player-area game-me">
          <div className="game-player-label">
            You
            {isMyTurn && state.status === 'InProgress' && (
              <span className="game-turn-badge game-turn-mine">Your turn</span>
            )}
          </div>
          <div className="game-piles-row">
            <div className="game-pile game-reserve">
              {me?.reserve?.length ? (
                <Card card={me.reserve[me.reserve.length - 1]} compact />
              ) : (
                <div className="game-pile-empty" />
              )}
            </div>
            <div className="game-pile game-waste">
              {me?.waste?.length ? (
                <Card card={me.waste[me.waste.length - 1]} compact />
              ) : (
                <div className="game-pile-empty" />
              )}
            </div>
          </div>
          <div className="game-available-cards">
            {me?.reserve?.length ? (
              <Card
                card={me.reserve[me.reserve.length - 1]}
                compact
                selected={selectedCard ? cardEq(selectedCard, me.reserve[me.reserve.length - 1]) : false}
                onClick={() => handleCardClick(me.reserve[me.reserve.length - 1])}
              />
            ) : null}
            {me?.staged_hand ? (
              <Card
                card={me.staged_hand}
                compact
                selected={selectedCard ? cardEq(selectedCard, me.staged_hand) : false}
                onClick={() => handleCardClick(me.staged_hand!)}
              />
            ) : null}
          </div>
          <div className="game-counts">
            Reserve: {me?.reserve?.length ?? 0} | Hand: {me?.hand?.length ?? 0} | Waste: {me?.waste?.length ?? 0}
          </div>
        </div>
      </div>

      <div className="game-actions">
        {canIDraw && (
          <button
            className="game-btn game-btn-draw"
            onClick={() => onMove(moveDrawFromHand())}
          >
            Draw
          </button>
        )}
        {canIDiscard && me?.staged_hand && (
          <button
            className="game-btn game-btn-discard"
            onClick={() => onMove(moveDiscardToWaste(me.staged_hand!))}
          >
            Discard to Waste
          </button>
        )}
        {state.status === 'InProgress' && (
          <button className="game-btn game-btn-resign" onClick={onResign}>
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
