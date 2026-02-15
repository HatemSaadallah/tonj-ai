import { useState, useRef, useEffect, type DragEvent } from 'react';
import type { Card as CardType, GameState } from '../game-types';
import { Card } from './Card';
import {
  moveDrawFromHand,
  moveDiscardToWaste,
  movePlay,
  zoneFoundation,
  zoneHouse,
  zoneOpponentReserve,
  zoneOpponentWaste,
} from '../moves';
import {
  canDrawFromHand,
  canDiscard,
  getLegalMoves,
  type LegalMove,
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

/** Encode a drop zone as a string for matching. */
type DropZone =
  | `foundation:${number}`
  | `house:${number}`
  | `opponentReserve:${number}`
  | `opponentWaste:${number}`
  | 'waste';

function legalMovesForCard(card: CardType, legalMoves: LegalMove[]): LegalMove[] {
  return legalMoves.filter(
    (m) => m.type === 'play' && m.card && cardEq(m.card, card)
  );
}

function dropZonesForCard(card: CardType, legalMoves: LegalMove[]): Set<DropZone> {
  const zones = new Set<DropZone>();
  for (const m of legalMovesForCard(card, legalMoves)) {
    if (!m.target) continue;
    if (m.target.type === 'foundation') zones.add(`foundation:${m.target.index}`);
    if (m.target.type === 'house') zones.add(`house:${m.target.index}`);
    if (m.target.type === 'opponentReserve') zones.add(`opponentReserve:${m.target.player}`);
    if (m.target.type === 'opponentWaste') zones.add(`opponentWaste:${m.target.player}`);
  }
  return zones;
}

function matchZone(m: LegalMove, zone: DropZone): boolean {
  if (!m.target) return false;
  if (m.target.type === 'foundation' && zone === `foundation:${m.target.index}`) return true;
  if (m.target.type === 'house' && zone === `house:${m.target.index}`) return true;
  if (m.target.type === 'opponentReserve' && zone === `opponentReserve:${m.target.player}`) return true;
  if (m.target.type === 'opponentWaste' && zone === `opponentWaste:${m.target.player}`) return true;
  return false;
}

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

export function GameBoard({ state, myIndex, connected, onMove, onResign }: GameBoardProps) {
  const [selectedCard, setSelectedCard] = useState<CardType | null>(null);

  // Use a ref so dragover/drop handlers always see the current dragged card
  // without waiting for a React re-render.
  const draggingCardRef = useRef<CardType | null>(null);
  const legalMovesRef = useRef<LegalMove[]>([]);

  // In test mode, compute legal moves for whoever's turn it is
  const activePlayer = state.turn_player;
  const legalMoves = getLegalMoves(state, activePlayer);
  useEffect(() => {
    legalMovesRef.current = legalMoves;
  });

  const me = state.players[myIndex];
  const active = state.players[activePlayer];
  const isMyTurn = state.turn_player === myIndex;
  const canIDraw = canDrawFromHand(state, activePlayer);
  const canIDiscard = canDiscard(state, activePlayer);

  // Log game state on every render
  useEffect(() => {
    console.log('[GameBoard] render', {
      myIndex,
      activePlayer,
      isMyTurn,
      turnPlayer: state.turn_player,
      legalMovesCount: legalMoves.length,
      legalMoves,
      activeReserveTop: active?.reserve?.length ? active.reserve[active.reserve.length - 1] : null,
      activeStagedHand: active?.staged_hand,
      canIDraw,
      canIDiscard,
    });
  }, [state, myIndex]);

  // --- Drag handlers ---
  const handleDragStart = (card: CardType, e: DragEvent<HTMLDivElement>) => {
    const zones = dropZonesForCard(card, legalMoves);
    console.log('[DragStart]', card, 'validZones:', [...zones]);
    e.dataTransfer.setData('application/json', JSON.stringify(card));
    e.dataTransfer.effectAllowed = 'move';
    draggingCardRef.current = card;
    setSelectedCard(null);
  };

  const handleDragEnd = () => {
    draggingCardRef.current = null;
  };

  // Uses ref so it works immediately, even before React re-renders after dragstart
  const handleDragOver = (zone: DropZone, e: DragEvent<HTMLDivElement>) => {
    const card = draggingCardRef.current;
    if (!card) return;
    const zones = dropZonesForCard(card, legalMovesRef.current);
    if (zones.has(zone)) {
      e.preventDefault();
      e.dataTransfer.dropEffect = 'move';
    }
  };

  const handleDrop = (zone: DropZone, e: DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    draggingCardRef.current = null;

    let card: CardType;
    try {
      card = JSON.parse(e.dataTransfer.getData('application/json'));
    } catch {
      console.warn('[Drop] failed to parse card from dataTransfer');
      return;
    }

    const movesForCard = legalMovesForCard(card, legalMovesRef.current);
    console.log('[Drop]', { zone, card, movesForCard });
    const match = movesForCard.find((m) => matchZone(m, zone));

    if (match?.target) {
      const target = toZoneTarget(match.target);
      const payload = movePlay(card, target);
      console.log('[Drop] sending move', JSON.stringify(payload));
      onMove(payload);
    } else {
      console.warn('[Drop] no matching legal move for zone', zone);
    }
  };

  // --- Click handlers ---
  // Clicking a card always toggles selection; then click a zone to play.
  const handleCardClick = (card: CardType) => {
    const plays = legalMovesForCard(card, legalMoves);
    console.log('[CardClick]', card, 'plays:', plays);
    if (selectedCard && cardEq(selectedCard, card)) {
      setSelectedCard(null); // deselect
    } else {
      setSelectedCard(card); // select regardless of available moves
    }
  };

  const handleZoneClick = (zone: DropZone) => {
    if (!selectedCard) return;
    const movesForCard = legalMovesForCard(selectedCard, legalMoves);
    const match = movesForCard.find((m) => matchZone(m, zone));
    if (match?.target) {
      const target = toZoneTarget(match.target);
      onMove(movePlay(selectedCard, target));
      setSelectedCard(null);
    }
  };

  // --- Helpers to check if a card is draggable ---
  const isCardDraggable = (card: CardType): boolean => {
    return legalMovesForCard(card, legalMoves).length > 0;
  };

  // No zone highlighting
  const zoneClass = (_zone: DropZone): string => '';


  // Drag event props for a drop zone
  const dropProps = (zone: DropZone) => ({
    onDragOver: (e: DragEvent<HTMLDivElement>) => handleDragOver(zone, e),
    onDrop: (e: DragEvent<HTMLDivElement>) => handleDrop(zone, e),
    onClick: () => handleZoneClick(zone),
  });

  // Draggable card render helper
  const renderDraggableCard = (card: CardType, compact = true) => {
    const draggable = isCardDraggable(card);
    return (
      <Card
        card={card}
        compact={compact}
        draggable={draggable}
        selected={selectedCard ? cardEq(selectedCard, card) : false}
        onClick={() => handleCardClick(card)}
        onDragStart={(e) => {
          handleDragStart(card, e);
        }}
      />
    );
  };

  const oppIndex = 1 - myIndex;

  // Detect Tonj event
  const lastEvent = state.last_event as Record<string, unknown> | null;
  const isTonjEvent = lastEvent && typeof lastEvent === 'object' && 'Tonj' in lastEvent;

  // Click on any empty area deselects the card
  const handleBoardClick = (e: React.MouseEvent<HTMLDivElement>) => {
    const target = e.target as HTMLElement;
    // If the click landed on a card or a button, don't deselect
    if (target.closest('.game-card') || target.closest('.game-btn') || target.closest('.game-pile')) return;
    setSelectedCard(null);
  };

  return (
    <div className="game-board" onDragEnd={handleDragEnd} onClick={handleBoardClick}>
      {isTonjEvent && (
        <div className="game-tonj-banner">TONJ! Turn stolen.</div>
      )}
      <div className="game-table">
        {/* Player 1 area */}
        <div className="game-player-area game-opponent">
          <div className="game-player-label">
            Player 2 ({state.players[1]?.id?.startsWith('AI ') ? state.players[1].id : 'Opponent'})
            {state.turn_player === 1 && state.status === 'InProgress' && (
              <span className="game-turn-badge game-turn-mine">Active turn</span>
            )}
          </div>
          <div className="game-piles-row">
            <div
              className={`game-pile game-reserve ${zoneClass(`opponentReserve:${oppIndex}`)}`}
              {...dropProps(`opponentReserve:${oppIndex}`)}
            >
              {state.players[1]?.reserve?.length ? (
                <Card card={state.players[1].reserve[state.players[1].reserve.length - 1]} compact />
              ) : (
                <div className="game-pile-empty" />
              )}
            </div>
            <div
              className={`game-pile game-waste ${zoneClass(`opponentWaste:${oppIndex}`)}`}
              {...dropProps(`opponentWaste:${oppIndex}`)}
            >
              {state.players[1]?.waste?.length ? (
                <Card card={state.players[1].waste[state.players[1].waste.length - 1]} compact />
              ) : (
                <div className="game-pile-empty" />
              )}
            </div>
          </div>
          <div className="game-available-cards">
            {state.turn_player === 1 && state.players[1]?.reserve?.length
              ? renderDraggableCard(state.players[1].reserve[state.players[1].reserve.length - 1])
              : null}
            {state.turn_player === 1 && state.players[1]?.staged_hand
              ? renderDraggableCard(state.players[1].staged_hand)
              : null}
          </div>
          <div className="game-counts">
            Reserve: {state.players[1]?.reserve?.length ?? 0} | Hand: {state.players[1]?.hand?.length ?? 0} | Waste: {state.players[1]?.waste?.length ?? 0}
          </div>
        </div>

        {/* Center: houses (4 left + 4 right), foundations 4x2 in middle */}
        <div className="game-center">
          <div className="game-center-layout">
            {/* Left: houses 0–3 */}
            <div className="game-houses-col">
              {[0, 1, 2, 3].map((i) => {
                const zone: DropZone = `house:${i}`;
                const house = state.houses?.[i];
                const topCard = house?.length ? house[house.length - 1] : null;
                return (
                  <div
                    key={`h-${i}`}
                    className={`game-pile game-house ${zoneClass(zone)}`}
                    {...dropProps(zone)}
                  >
                    {topCard ? renderDraggableCard(topCard) : <div className="game-pile-empty" />}
                  </div>
                );
              })}
            </div>
            {/* Center: 4x2 foundations */}
            <div className="game-center-2x4">
              {state.foundations?.slice(0, 8).map((f, i) => {
                const zone: DropZone = `foundation:${i}`;
                const topCard = f?.cards?.length ? f.cards[f.cards.length - 1] : null;
                return (
                  <div
                    key={`f-${i}`}
                    className={`game-pile game-foundation ${zoneClass(zone)}`}
                    {...dropProps(zone)}
                  >
                    {topCard ? (
                      <Card card={topCard} compact />
                    ) : (
                      <div className="game-pile-empty game-foundation-empty">
                        <span>A</span>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
            {/* Right: houses 4–7 */}
            <div className="game-houses-col">
              {[4, 5, 6, 7].map((i) => {
                const zone: DropZone = `house:${i}`;
                const house = state.houses?.[i];
                const topCard = house?.length ? house[house.length - 1] : null;
                return (
                  <div
                    key={`h-${i}`}
                    className={`game-pile game-house ${zoneClass(zone)}`}
                    {...dropProps(zone)}
                  >
                    {topCard ? renderDraggableCard(topCard) : <div className="game-pile-empty" />}
                  </div>
                );
              })}
            </div>
          </div>
        </div>

        {/* Player 0 area */}
        <div className="game-player-area game-me">
          <div className="game-player-label">
            Player 1 ({state.players[0]?.id?.startsWith('AI ') ? state.players[0].id : 'You'})
            {state.turn_player === 0 && state.status === 'InProgress' && (
              <span className="game-turn-badge game-turn-mine">Active turn</span>
            )}
          </div>
          <div className="game-piles-row">
            <div className="game-pile game-reserve">
              {state.players[0]?.reserve?.length ? (
                <Card card={state.players[0].reserve[state.players[0].reserve.length - 1]} compact />
              ) : (
                <div className="game-pile-empty" />
              )}
            </div>
            <div className="game-pile game-waste">
              {state.players[0]?.waste?.length ? (
                <Card card={state.players[0].waste[state.players[0].waste.length - 1]} compact />
              ) : (
                <div className="game-pile-empty" />
              )}
            </div>
          </div>
          <div className="game-available-cards">
            {state.turn_player === 0 && state.players[0]?.reserve?.length
              ? renderDraggableCard(state.players[0].reserve[state.players[0].reserve.length - 1])
              : null}
            {state.turn_player === 0 && state.players[0]?.staged_hand
              ? renderDraggableCard(state.players[0].staged_hand)
              : null}
          </div>
          <div className="game-counts">
            Reserve: {state.players[0]?.reserve?.length ?? 0} | Hand: {state.players[0]?.hand?.length ?? 0} | Waste: {state.players[0]?.waste?.length ?? 0}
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
