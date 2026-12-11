import { useRef, useState, useEffect, useCallback, useMemo } from 'react';
import type { Card as CardType, GameEvent, ViewerGameState } from '../../game-types';
import {
  canDiscard,
  canDrawFromHand,
  cardEquals,
  getFoundationPlayableCards,
  getLegalMoves,
  reserveHasPlay,
} from '../../legal-moves';
import type { LegalMove } from '../../legal-moves';
import { moveDrawFromHand, moveDiscardToWaste } from '../../moves';
import { playCardDraw, playTonj } from '../../sounds';
import type { BoardRenderProps, GameBoardProps } from './types';
import { useTurnTimer } from './useTurnTimer';
import { useCardAnimation } from './useCardAnimation';
import { useDragAndDrop } from './useDragAndDrop';
import { useCardInteraction } from './useCardInteraction';
import { PlayerArea } from './PlayerArea';
import { CenterArea } from './CenterArea';
import { FlyingCardOverlay } from './FlyingCardOverlay';

const NOTIFICATION_MS = 3000;
const NO_MOVES: LegalMove[] = [];

type TonjDetails = Extract<GameEvent, { Tonj: unknown }>['Tonj'];

/** Cards to highlight after a Tonj: the server's missed card, or a best guess from the board. */
function tonjHighlightCards(state: ViewerGameState, tonj: TonjDetails | null): CardType[] {
  if (!tonj) return [];
  if (tonj.missed_card) return [tonj.missed_card];
  return getFoundationPlayableCards(state, 1 - tonj.player);
}

export function GameBoard({ state, myIndex, connected, onMove, animationTriggerRef }: GameBoardProps) {
  const boardRef = useRef<HTMLDivElement>(null);
  const opponentIdx = 1 - myIndex;

  // Nothing is interactive unless it is the viewer's turn in a running game.
  const isMyTurn = state.status === 'InProgress' && state.turn_player === myIndex;
  // Memoised: the turn timer re-renders the board every tick.
  const legalMoves = useMemo(
    () => (isMyTurn ? getLegalMoves(state, myIndex) : NO_MOVES),
    [isMyTurn, state, myIndex],
  );
  const canIDraw = isMyTurn && canDrawFromHand(state, myIndex);
  const canIDiscard = isMyTurn && canDiscard(state, myIndex);
  const reserveBlocks = isMyTurn && reserveHasPlay(state, myIndex);
  const stagedCard = state.players[myIndex]?.staged_hand ?? null;

  // Notification banner (e.g. "Reserve still has a valid move")
  const [notification, setNotification] = useState<string | null>(null);
  const notifTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  useEffect(
    () => () => {
      if (notifTimer.current !== null) clearTimeout(notifTimer.current);
    },
    [],
  );
  const showNotification = useCallback((msg: string) => {
    setNotification(msg);
    if (notifTimer.current !== null) clearTimeout(notifTimer.current);
    notifTimer.current = setTimeout(() => setNotification(null), NOTIFICATION_MS);
  }, []);

  const timeLeft = useTurnTimer(state, myIndex);
  const { flyingCards, animateAndMove, animateOnly, removeFlyingCard, getZoneRect } = useCardAnimation(
    boardRef,
    onMove,
  );
  useEffect(() => {
    if (!animationTriggerRef) return;
    animationTriggerRef.current = animateOnly;
    return () => {
      animationTriggerRef.current = null;
    };
  }, [animateOnly, animationTriggerRef]);

  const tonj = state.last_event && 'Tonj' in state.last_event ? state.last_event.Tonj : null;
  const isTonjEvent = tonj !== null;
  const prevTonjRef = useRef(false);
  useEffect(() => {
    if (isTonjEvent && !prevTonjRef.current) playTonj();
    prevTonjRef.current = isTonjEvent;
  }, [isTonjEvent]);

  const highlighted = useMemo(() => tonjHighlightCards(state, tonj), [state, tonj]);
  const isTonjCard = useCallback(
    (card: CardType) => highlighted.some((c) => cardEquals(c, card)),
    [highlighted],
  );

  const [selectedCard, setSelectedCard] = useState<CardType | null>(null);
  const drag = useDragAndDrop({
    myIndex,
    legalMoves,
    animateAndMove,
    clearSelection: () => setSelectedCard(null),
  });
  const interaction = useCardInteraction({
    myIndex,
    isMyTurn,
    legalMoves,
    canIDiscard,
    stagedCard,
    selectedCard,
    setSelectedCard,
    drag,
    animateAndMove,
    isTonjCard,
  });

  /** Hide card at source or destination while it's flying (avoids instant appearance at dest) */
  const hiddenByAnimation = useCallback(
    (card: CardType) => flyingCards.some((fc) => cardEquals(fc.card, card)),
    [flyingCards],
  );

  const handleDraw = () => {
    if (reserveBlocks) {
      showNotification('Reserve still has a valid move — play it first!');
      return;
    }
    if (!canIDraw) return;
    playCardDraw();
    onMove(moveDrawFromHand());
  };

  const handleDiscard = () => {
    if (!canIDiscard || !stagedCard) return;
    setSelectedCard(null);
    animateAndMove(stagedCard, `waste-${myIndex}`, moveDiscardToWaste(stagedCard));
  };

  const renderProps: BoardRenderProps = {
    renderInteractiveCard: interaction.renderInteractiveCard,
    zoneClass: interaction.zoneClass,
    dropProps: interaction.dropProps,
    hiddenByAnimation,
    isTonjCard,
  };

  return (
    <div
      className="game-board"
      ref={boardRef}
      onDragEnd={drag.handleDragEnd}
      onClick={interaction.handleBoardClick}
    >
      {isTonjEvent && <div className="game-tonj-banner">TONJ! Turn stolen.</div>}
      {notification && (
        <div className="game-notification" role="status">
          {notification}
        </div>
      )}

      <div className="game-table">
        {/* Seat-relative: the opponent always sits at the top, the viewer at the bottom. */}
        <PlayerArea
          state={state}
          playerIdx={opponentIdx}
          isMe={false}
          interactive={false}
          timeLeft={timeLeft}
          canIDraw={false}
          reserveBlocks={false}
          onDraw={handleDraw}
          {...renderProps}
        />

        <CenterArea state={state} flyingCards={flyingCards} {...renderProps} />

        <PlayerArea
          state={state}
          playerIdx={myIndex}
          isMe
          interactive={isMyTurn}
          timeLeft={timeLeft}
          canIDraw={canIDraw}
          reserveBlocks={reserveBlocks}
          onDraw={handleDraw}
          {...renderProps}
        />
      </div>

      {state.status === 'InProgress' && (
        <div className="game-actions">
          <button
            type="button"
            className="game-btn game-btn-draw"
            onClick={handleDraw}
            disabled={!canIDraw && !reserveBlocks}
            title={reserveBlocks ? 'Your reserve card has a play — use it first' : undefined}
          >
            Draw
          </button>
          <button
            type="button"
            className="game-btn game-btn-discard"
            onClick={handleDiscard}
            disabled={!canIDiscard}
            title={stagedCard && isMyTurn && !canIDiscard ? 'This card still has a play' : undefined}
          >
            Discard to Waste
          </button>
          <span className="game-turn-hint">{isMyTurn ? 'Your turn' : "Opponent's turn"}</span>
          {!connected && <span className="game-disconnected">Reconnecting…</span>}
        </div>
      )}

      {flyingCards.map((fc) => (
        <FlyingCardOverlay
          key={fc.id}
          flyingCard={fc}
          getZoneRect={getZoneRect}
          onDone={() => removeFlyingCard(fc.id)}
        />
      ))}
    </div>
  );
}
