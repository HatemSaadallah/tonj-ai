import { useState, useRef, useEffect, useCallback, useMemo, type DragEvent } from 'react';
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

/** Flying card animation state */
interface FlyingCard {
  card: CardType;
  fromRect: DOMRect;
  toZone: string; // data-zone value of the destination
  id: number;
}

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
  const [flyingCards, setFlyingCards] = useState<FlyingCard[]>([]);
  const flyIdRef = useRef(0);
  const boardRef = useRef<HTMLDivElement>(null);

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
  const canIDraw = canDrawFromHand(state, activePlayer);
  const canIDiscard = canDiscard(state, activePlayer);

  // --- Turn countdown timer (20s, resets on every state change) ---
  const TURN_TIME = 20;
  // Derive a fingerprint from state so we can detect changes
  const stateFingerprint = `${state.turn_player}-${state.players[0]?.reserve?.length}-${state.players[0]?.hand?.length}-${state.players[0]?.waste?.length}-${state.players[1]?.reserve?.length}-${state.players[1]?.hand?.length}-${state.players[1]?.waste?.length}-${state.foundations?.map(f => f.cards.length).join(',')}-${state.houses?.map(h => h.length).join(',')}`;

  // Compute a deadline that resets whenever stateFingerprint changes
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const turnDeadline = useMemo(() => Date.now() + TURN_TIME * 1000, [stateFingerprint]);
  const [timeLeft, setTimeLeft] = useState(TURN_TIME);

  // Tick the countdown based on deadline
  useEffect(() => {
    if (state.status !== 'InProgress') return;
    const tick = () => {
      const remaining = Math.max(0, Math.ceil((turnDeadline - Date.now()) / 1000));
      setTimeLeft(remaining);
    };
    tick();
    const interval = setInterval(tick, 250);
    return () => clearInterval(interval);
  }, [turnDeadline, state.status]);

  // Auto-play when timer hits 0: pick any legal move for the active player
  useEffect(() => {
    if (timeLeft !== 0 || state.status !== 'InProgress') return;
    const moves = getLegalMoves(state, state.turn_player);
    if (moves.length === 0) {
      onResign();
      return;
    }
    // Prefer foundation plays, then house plays, then draw, then discard
    const play = moves.find((m) => m.type === 'play' && m.target?.type === 'foundation')
      ?? moves.find((m) => m.type === 'play')
      ?? moves.find((m) => m.type === 'draw')
      ?? moves.find((m) => m.type === 'discard');
    if (!play) { onResign(); return; }

    if (play.type === 'draw') {
      onMove(moveDrawFromHand());
    } else if (play.type === 'discard' && play.card) {
      onMove(moveDiscardToWaste(play.card));
    } else if (play.type === 'play' && play.card && play.target) {
      const target = toZoneTarget(play.target);
      onMove(movePlay(play.card, target));
    }
  }, [timeLeft, state, onMove, onResign]);

  /** Find a card element's bounding rect by searching for it in the board */
  const getCardRect = useCallback((card: CardType): DOMRect | null => {
    if (!boardRef.current) return null;
    const els = boardRef.current.querySelectorAll(
      `.game-card[data-suit="${card.suit}"][data-rank="${card.rank}"][data-deck="${card.deck_id}"]`
    );
    if (els.length > 0) return els[0].getBoundingClientRect();
    return null;
  }, []);

  /** Find a zone element's bounding rect */
  const getZoneRect = useCallback((zone: string): DOMRect | null => {
    if (!boardRef.current) return null;
    const el = boardRef.current.querySelector(`[data-zone="${zone}"]`);
    if (el) return el.getBoundingClientRect();
    return null;
  }, []);

  /** Launch a flying card animation, then send the move */
  const animateAndMove = useCallback((card: CardType, toZone: string, movePayload: unknown) => {
    const fromRect = getCardRect(card);
    if (!fromRect) {
      // Can't find source — just send move immediately
      onMove(movePayload);
      return;
    }
    const id = ++flyIdRef.current;
    setFlyingCards((prev) => [...prev, { card, fromRect, toZone, id }]);
    // Send the move after a short delay so animation starts from source position
    setTimeout(() => onMove(movePayload), 50);
  }, [getCardRect, onMove]);

  /** Remove a flying card after animation completes */
  const removeFlyingCard = useCallback((id: number) => {
    setFlyingCards((prev) => prev.filter((fc) => fc.id !== id));
  }, []);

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

    // Allow dropping staged hand onto own waste
    if (zone === 'waste') {
      const ap = state.turn_player;
      const staged = state.players[ap]?.staged_hand;
      if (staged && cardEq(staged, card)) {
        e.preventDefault();
        e.dataTransfer.dropEffect = 'move';
      }
      return;
    }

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

    // Dropping on own waste = discard
    if (zone === 'waste') {
      const ap = state.turn_player;
      const staged = state.players[ap]?.staged_hand;
      if (staged && cardEq(staged, card)) {
        console.log('[Drop] discard to waste', card);
        animateAndMove(card, `waste-${ap}`, moveDiscardToWaste(card));
      }
      return;
    }

    const movesForCard = legalMovesForCard(card, legalMovesRef.current);
    console.log('[Drop]', { zone, card, movesForCard });
    const match = movesForCard.find((m) => matchZone(m, zone));

    if (match?.target) {
      const target = toZoneTarget(match.target);
      const payload = movePlay(card, target);
      console.log('[Drop] sending move', JSON.stringify(payload));
      animateAndMove(card, zone, payload);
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

    // Clicking own waste with staged hand selected = discard
    if (zone === 'waste') {
      const ap = state.turn_player;
      const staged = state.players[ap]?.staged_hand;
      if (staged && cardEq(staged, selectedCard)) {
        animateAndMove(selectedCard, `waste-${ap}`, moveDiscardToWaste(selectedCard));
        setSelectedCard(null);
      }
      return;
    }

    const movesForCard = legalMovesForCard(selectedCard, legalMoves);
    const match = movesForCard.find((m) => matchZone(m, zone));
    if (match?.target) {
      const target = toZoneTarget(match.target);
      animateAndMove(selectedCard, zone, movePlay(selectedCard, target));
      setSelectedCard(null);
    }
  };

  // --- Helpers to check if a card is draggable ---
  const isCardDraggable = (card: CardType): boolean => {
    return legalMovesForCard(card, legalMoves).length > 0;
  };

  // No zone highlighting
  // eslint-disable-next-line @typescript-eslint/no-unused-vars
  const zoneClass = (_zone: DropZone): string => '';


  // Drag event props for a drop zone
  const dropProps = (zone: DropZone) => ({
    'data-zone': zone,
    onDragOver: (e: DragEvent<HTMLDivElement>) => handleDragOver(zone, e),
    onDrop: (e: DragEvent<HTMLDivElement>) => handleDrop(zone, e),
    onClick: () => handleZoneClick(zone),
  });

  // Waste pile: accepts both opponent loading AND own discard
  const wasteDropProps = (playerIdx: number) => {
    const oppWasteZone: DropZone = `opponentWaste:${playerIdx}`;
    return {
      'data-zone': `waste-${playerIdx}`,
      onDragOver: (e: DragEvent<HTMLDivElement>) => {
        handleDragOver('waste', e);
        handleDragOver(oppWasteZone, e);
      },
      onDrop: (e: DragEvent<HTMLDivElement>) => {
        // Try discard first, then opponent loading
        handleDrop('waste', e);
        handleDrop(oppWasteZone, e);
      },
      onClick: () => {
        handleZoneClick('waste');
        handleZoneClick(oppWasteZone);
      },
    };
  };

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
    <div className="game-board" ref={boardRef} onDragEnd={handleDragEnd} onClick={handleBoardClick}>
      {isTonjEvent && (
        <div className="game-tonj-banner">TONJ! Turn stolen.</div>
      )}
      <div className="game-table">
        {/* Opponent (Player 2) area — Reserve | Waste | Hand  left→right */}
        <div className="game-player-area game-opponent">
          <div className="game-player-label">
            Player 2 ({state.players[1]?.id?.startsWith('AI ') ? state.players[1].id : 'Opponent'})
            {state.turn_player === 1 && state.status === 'InProgress' && (
              <>
                <span className="game-turn-badge game-turn-mine">Active turn</span>
                <span className={`game-timer ${timeLeft <= 5 ? 'game-timer-danger' : ''}`}>{timeLeft}s</span>
              </>
            )}
          </div>
          <div className="game-player-row">
            {/* Reserve */}
            <div className="game-player-pile">
              <div className="game-pile-label">Reserve ({state.players[1]?.reserve?.length ?? 0})</div>
              <div
                className={`game-pile game-reserve ${zoneClass(`opponentReserve:${oppIndex}`)}`}
                {...dropProps(`opponentReserve:${oppIndex}`)}
              >
                {state.players[1]?.reserve?.length ? (
                  state.turn_player === 1
                    ? renderDraggableCard(state.players[1].reserve[state.players[1].reserve.length - 1])
                    : <Card card={state.players[1].reserve[state.players[1].reserve.length - 1]} compact onClick={() => handleCardClick(state.players[1].reserve[state.players[1].reserve.length - 1])} />
                ) : (
                  <div className="game-pile-empty" />
                )}
              </div>
            </div>
            {/* Waste — accepts opponent loading + own discard */}
            <div className="game-player-pile">
              <div className="game-pile-label">Waste ({state.players[1]?.waste?.length ?? 0})</div>
              <div
                className="game-pile game-waste"
                {...wasteDropProps(1)}
              >
                {state.players[1]?.waste?.length ? (
                  <Card card={state.players[1].waste[state.players[1].waste.length - 1]} compact onClick={() => handleCardClick(state.players[1].waste[state.players[1].waste.length - 1])} />
                ) : (
                  <div className="game-pile-empty" />
                )}
              </div>
            </div>
            {/* Hand (staged card or draw pile) */}
            <div className="game-player-pile">
              <div className="game-pile-label">Hand ({state.players[1]?.hand?.length ?? 0})</div>
              <div className="game-pile game-hand-pile">
                {state.players[1]?.staged_hand ? (
                  state.turn_player === 1
                    ? renderDraggableCard(state.players[1].staged_hand)
                    : <Card card={state.players[1].staged_hand} compact onClick={() => handleCardClick(state.players[1].staged_hand!)} />
                ) : state.players[1]?.hand?.length ? (
                  <Card
                    card={{ suit: 'Spades', rank: 'Ace', deck_id: 99 }}
                    faceDown
                    compact
                    onClick={canIDraw && state.turn_player === 1 ? () => onMove(moveDrawFromHand()) : undefined}
                  />
                ) : (
                  <div className="game-pile-empty" />
                )}
              </div>
            </div>
          </div>
        </div>

        {/* Center: houses (4 left + 4 right), foundations 4x2 in middle */}
        <div className="game-center">
          <div className="game-center-layout">
            {/* Left: houses 0–3 */}
            <div className="game-houses-col">
              {[0, 1, 2, 3].map((i) => {
                const zone: DropZone = `house:${i}`;
                const cards = state.houses?.[i] ?? [];
                return (
                  <div
                    key={`h-${i}`}
                    className={`game-pile game-house ${zoneClass(zone)}`}
                    {...dropProps(zone)}
                  >
                    {cards.length > 0 ? (
                      <div className="house-stack">
                        {cards.length > 1 && (
                          <span className="house-count">{cards.length}</span>
                        )}
                        <div className="house-cards">
                          {cards.map((c, ci) => (
                            <div
                              key={`${c.suit}-${c.rank}-${c.deck_id}`}
                              className="house-card-wrapper"
                              style={{ '--card-index': ci } as React.CSSProperties}
                            >
                              {ci === cards.length - 1 ? renderDraggableCard(c) : <Card card={c} compact />}
                            </div>
                          ))}
                        </div>
                      </div>
                    ) : (
                      <div className="game-pile-empty" />
                    )}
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
                const cards = state.houses?.[i] ?? [];
                return (
                  <div
                    key={`h-${i}`}
                    className={`game-pile game-house ${zoneClass(zone)}`}
                    {...dropProps(zone)}
                  >
                    {cards.length > 0 ? (
                      <div className="house-stack">
                        {cards.length > 1 && (
                          <span className="house-count">{cards.length}</span>
                        )}
                        <div className="house-cards">
                          {cards.map((c, ci) => (
                            <div
                              key={`${c.suit}-${c.rank}-${c.deck_id}`}
                              className="house-card-wrapper"
                              style={{ '--card-index': ci } as React.CSSProperties}
                            >
                              {ci === cards.length - 1 ? renderDraggableCard(c) : <Card card={c} compact />}
                            </div>
                          ))}
                        </div>
                      </div>
                    ) : (
                      <div className="game-pile-empty" />
                    )}
                  </div>
                );
              })}
            </div>
          </div>
        </div>

        {/* Player 1 (You) area — Reserve | Waste | Hand  left→right */}
        <div className="game-player-area game-me">
          <div className="game-player-label">
            Player 1 ({state.players[0]?.id?.startsWith('AI ') ? state.players[0].id : 'You'})
            {state.turn_player === 0 && state.status === 'InProgress' && (
              <>
                <span className="game-turn-badge game-turn-mine">Active turn</span>
                <span className={`game-timer ${timeLeft <= 5 ? 'game-timer-danger' : ''}`}>{timeLeft}s</span>
              </>
            )}
          </div>
          <div className="game-player-row">
            {/* Reserve */}
            <div className="game-player-pile">
              <div className="game-pile-label">Reserve ({state.players[0]?.reserve?.length ?? 0})</div>
              <div className="game-pile game-reserve">
                {state.players[0]?.reserve?.length ? (
                  state.turn_player === 0
                    ? renderDraggableCard(state.players[0].reserve[state.players[0].reserve.length - 1])
                    : <Card card={state.players[0].reserve[state.players[0].reserve.length - 1]} compact onClick={() => handleCardClick(state.players[0].reserve[state.players[0].reserve.length - 1])} />
                ) : (
                  <div className="game-pile-empty" />
                )}
              </div>
            </div>
            {/* Waste — accepts opponent loading + own discard */}
            <div className="game-player-pile">
              <div className="game-pile-label">Waste ({state.players[0]?.waste?.length ?? 0})</div>
              <div
                className="game-pile game-waste"
                {...wasteDropProps(0)}
              >
                {state.players[0]?.waste?.length ? (
                  <Card card={state.players[0].waste[state.players[0].waste.length - 1]} compact onClick={() => handleCardClick(state.players[0].waste[state.players[0].waste.length - 1])} />
                ) : (
                  <div className="game-pile-empty" />
                )}
              </div>
            </div>
            {/* Hand (staged card or draw pile) */}
            <div className="game-player-pile">
              <div className="game-pile-label">Hand ({state.players[0]?.hand?.length ?? 0})</div>
              <div className="game-pile game-hand-pile">
                {state.players[0]?.staged_hand ? (
                  state.turn_player === 0
                    ? renderDraggableCard(state.players[0].staged_hand)
                    : <Card card={state.players[0].staged_hand} compact onClick={() => handleCardClick(state.players[0].staged_hand!)} />
                ) : state.players[0]?.hand?.length ? (
                  <Card
                    card={{ suit: 'Spades', rank: 'Ace', deck_id: 99 }}
                    faceDown
                    compact
                    onClick={canIDraw && state.turn_player === 0 ? () => onMove(moveDrawFromHand()) : undefined}
                  />
                ) : (
                  <div className="game-pile-empty" />
                )}
              </div>
            </div>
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

      {/* Flying card animations */}
      {flyingCards.map((fc) => (
        <FlyingCardOverlay
          key={fc.id}
          flyingCard={fc}
          boardRef={boardRef}
          getZoneRect={getZoneRect}
          onDone={() => removeFlyingCard(fc.id)}
        />
      ))}
    </div>
  );
}

/** Renders an absolutely-positioned card that flies from source to destination */
function FlyingCardOverlay({
  flyingCard,
  boardRef,
  getZoneRect,
  onDone,
}: {
  flyingCard: FlyingCard;
  boardRef: React.RefObject<HTMLDivElement | null>;
  getZoneRect: (zone: string) => DOMRect | null;
  onDone: () => void;
}) {
  const elRef = useRef<HTMLDivElement>(null);
  const [style, setStyle] = useState<React.CSSProperties>({});

  useEffect(() => {
    const boardRect = boardRef.current?.getBoundingClientRect();
    if (!boardRect) { onDone(); return; }

    const from = flyingCard.fromRect;
    // Start position relative to board
    const startX = from.left - boardRect.left;
    const startY = from.top - boardRect.top;

    // Set initial position (no transition)
    setStyle({
      position: 'absolute',
      left: startX,
      top: startY,
      width: from.width,
      height: from.height,
      zIndex: 100,
      pointerEvents: 'none',
      transition: 'none',
      opacity: 1,
    });

    // On next frame, find destination and animate
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        const toRect = getZoneRect(flyingCard.toZone);
        if (!toRect || !boardRect) { onDone(); return; }

        const endX = toRect.left - boardRect.left + (toRect.width - from.width) / 2;
        const endY = toRect.top - boardRect.top + (toRect.height - from.height) / 2;

        setStyle((prev) => ({
          ...prev,
          left: endX,
          top: endY,
          transition: 'left 0.35s ease-in-out, top 0.35s ease-in-out, opacity 0.1s ease 0.25s',
        }));

        // Clean up after animation
        setTimeout(onDone, 400);
      });
    });
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <div ref={elRef} style={style}>
      <Card card={flyingCard.card} compact />
    </div>
  );
}
