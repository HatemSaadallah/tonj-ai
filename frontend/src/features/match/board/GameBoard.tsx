import { memo, useRef, useState, useEffect, useCallback, useMemo } from 'react';
import type { Card as CardType, GameEvent, ViewerGameState } from '@/engine/types';
import {
  canDiscard,
  canDrawFromHand,
  cardEquals,
  getFoundationPlayableCards,
  getLegalMoves,
  reserveHasPlay,
} from '@/engine/legalMoves';
import type { LegalMove } from '@/engine/legalMoves';
import { moveDrawFromHand, moveDiscardToWaste } from '@/engine/moves';
import { playCardDraw, playTonj } from '@/services/sounds';
import type { BoardRenderProps, GameBoardProps } from './types';
import { useCardAnimation } from '@/features/match/board/hooks/useCardAnimation';
import { useDragAndDrop } from '@/features/match/board/hooks/useDragAndDrop';
import { useCardInteraction } from '@/features/match/board/hooks/useCardInteraction';
import { PlayerArea } from './PlayerArea';
import { CenterArea } from './CenterArea';
import { FlyingCardOverlay } from './FlyingCardOverlay';

const NOTIFICATION_MS = 3000;
/** How long the TONJ! slash banner stays up before it sweeps away. */
const TONJ_SLASH_MS = 1600;
const NO_MOVES: LegalMove[] = [];

type TonjDetails = Extract<GameEvent, { Tonj: unknown }>['Tonj'];

/**
 * Counts rising edges of the Tonj event, plays the sting once per edge and hides each banner
 * after TONJ_SLASH_MS. The edge is detected during render (React's "adjust state on prop change"
 * pattern) so no effect has to set state synchronously; only the sound and timer run in an effect.
 */
function useTonjSlash(isTonjEvent: boolean): number | null {
  const [prevTonj, setPrevTonj] = useState(false);
  const [slashId, setSlashId] = useState(0);
  const [dismissedId, setDismissedId] = useState(0);
  if (isTonjEvent !== prevTonj) {
    setPrevTonj(isTonjEvent);
    if (isTonjEvent) setSlashId((id) => id + 1);
  }
  useEffect(() => {
    if (slashId === 0) return;
    playTonj();
    const timer = setTimeout(() => setDismissedId(slashId), TONJ_SLASH_MS);
    return () => clearTimeout(timer);
  }, [slashId]);
  return slashId > dismissedId ? slashId : null;
}

/** Cards to highlight after a Tonj: the server's missed card, or a best guess from the board. */
function tonjHighlightCards(state: ViewerGameState, tonj: TonjDetails | null): CardType[] {
  if (!tonj) return [];
  if (tonj.missed_card) return [tonj.missed_card];
  return getFoundationPlayableCards(state, 1 - tonj.player);
}

/**
 * Memoised: chat, reactions and other page state re-render `Match` often, and every prop here is
 * stable between game-state updates.
 */
export const GameBoard = memo(function GameBoard({
  state,
  myIndex,
  connected,
  onMove,
  animationTriggerRef,
}: GameBoardProps) {
  const boardRef = useRef<HTMLDivElement>(null);
  const opponentIdx = 1 - myIndex;

  // Nothing is interactive unless it is the viewer's turn in a running game.
  const isMyTurn = state.status === 'InProgress' && state.turn_player === myIndex;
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

  const { flyingCards, animateAndMove, dropAndMove, animateOnly, removeFlyingCard, getZoneRect } = useCardAnimation(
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
  const tonjSlashId = useTonjSlash(tonj !== null);

  const highlighted = useMemo(() => tonjHighlightCards(state, tonj), [state, tonj]);
  const isTonjCard = useCallback(
    (card: CardType) => highlighted.some((c) => cardEquals(c, card)),
    [highlighted],
  );

  const [selectedCard, setSelectedCard] = useState<CardType | null>(null);
  const drag = useDragAndDrop({
    myIndex,
    legalMoves,
    animateAndMove: dropAndMove,
    clearSelection: () => setSelectedCard(null),
  });
  const interaction = useCardInteraction({
    myIndex,
    isMyTurn,
    legalMoves,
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
      {tonjSlashId !== null && (
        <div key={tonjSlashId} className="tonj-slash-overlay" role="alert">
          <div className="tonj-slash-ribbon">
            <span className="tonj-slash-title">TONJ!</span>
            <span className="tonj-slash-subtitle">Turn stolen</span>
          </div>
        </div>
      )}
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
            <svg className="game-btn-icon" viewBox="0 0 16 16" aria-hidden focusable="false">
              <rect x="2.5" y="3.5" width="7" height="10" rx="1.2" />
              <rect x="6.5" y="1.5" width="7" height="10" rx="1.2" />
            </svg>
            Draw
          </button>
          <button
            type="button"
            className="game-btn game-btn-discard"
            onClick={handleDiscard}
            disabled={!canIDiscard}
            title={stagedCard && isMyTurn && !canIDiscard ? 'This card still has a play' : undefined}
          >
            <svg className="game-btn-icon" viewBox="0 0 16 16" aria-hidden focusable="false">
              <path d="M3 8h8M8 4.5 11.5 8 8 11.5" />
              <rect x="12.5" y="3" width="1.5" height="10" rx="0.6" />
            </svg>
            <span>
              Discard<span className="game-btn-extra"> to Waste</span>
            </span>
          </button>
          <span className={`game-turn-hint ${isMyTurn ? 'game-turn-hint-mine' : ''}`}>
            <span className="game-turn-dot" aria-hidden />
            {isMyTurn ? 'Your turn' : "Opponent's turn"}
          </span>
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
});
