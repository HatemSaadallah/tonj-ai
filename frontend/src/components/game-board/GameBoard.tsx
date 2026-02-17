import { useRef, useState, useEffect, useCallback } from 'react';
import type { LegalMove } from '../../legal-moves';
import { getLegalMoves, canDrawFromHand, canDiscard, reserveHasPlay, getFoundationPlayableCards, cardEquals } from '../../legal-moves';
import { cardEq } from './moveHelpers';
import { moveDrawFromHand, moveDiscardToWaste } from '../../moves';
import { playCardDraw, playCardDiscard, playTonj } from '../../sounds';
import type { Card as CardType } from '../../game-types';
import type { GameBoardProps } from './types';
import { useTurnTimer } from './useTurnTimer';
import { useCardAnimation } from './useCardAnimation';
import { useDragAndDrop } from './useDragAndDrop';
import { useCardInteraction } from './useCardInteraction';
import { PlayerArea } from './PlayerArea';
import { CenterArea } from './CenterArea';
import { FlyingCardOverlay } from './FlyingCardOverlay';

export function GameBoard({ state, myIndex, connected, onMove, animationTriggerRef }: GameBoardProps) {
  const boardRef = useRef<HTMLDivElement>(null);
  const legalMovesRef = useRef<LegalMove[]>([]);

  const activePlayer = state.turn_player;
  const legalMoves = getLegalMoves(state, activePlayer);
  useEffect(() => {
    legalMovesRef.current = legalMoves;
  });

  const me = state.players[myIndex];
  const canIDraw = canDrawFromHand(state, activePlayer);
  const canIDiscard = canDiscard(state, activePlayer);
  const reserveBlocks = reserveHasPlay(state, activePlayer);

  // Notification banner (e.g. "Reserve still has a valid move")
  const [notification, setNotification] = useState<string | null>(null);
  const notifTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const showNotification = useCallback((msg: string) => {
    setNotification(msg);
    if (notifTimer.current) clearTimeout(notifTimer.current);
    notifTimer.current = setTimeout(() => setNotification(null), 3000);
  }, []);

  const handleReserveBlocked = useCallback(() => {
    showNotification('Reserve still has a valid move — play it first!');
  }, [showNotification]);

  // Hooks
  const timeLeft = useTurnTimer(state);
  const { flyingCards, animateAndMove, animateOnly, removeFlyingCard, getZoneRect } = useCardAnimation(boardRef, onMove);
  useEffect(() => {
    if (animationTriggerRef) animationTriggerRef.current = animateOnly;
    return () => {
      if (animationTriggerRef) animationTriggerRef.current = null;
    };
  }, [animateOnly, animationTriggerRef]);
  // Detect Tonj event
  const lastEvent = state.last_event as Record<string, unknown> | null;
  const isTonjEvent = lastEvent && typeof lastEvent === 'object' && 'Tonj' in lastEvent;
  const prevTonjRef = useRef(false);
  useEffect(() => {
    if (isTonjEvent && !prevTonjRef.current) playTonj();
    prevTonjRef.current = !!isTonjEvent;
  }, [isTonjEvent]);

  // When Tonj: highlight the card(s) that should have gone to foundation.
  // Exclude cards in the opponent's hand pile — those are hidden and shouldn't count.
  const tonjHighlightCards = (() => {
    if (!isTonjEvent || !lastEvent?.Tonj) return null;
    const tonjData = lastEvent.Tonj as { player?: number };
    const tonjBeneficiary = typeof tonjData?.player === 'number' ? tonjData.player : null;
    if (tonjBeneficiary == null) return null;
    const tonjVictim = 1 - tonjBeneficiary;
    const victimHand = state.players[tonjVictim]?.hand ?? [];
    const candidates = getFoundationPlayableCards(state, tonjVictim);
    return candidates.filter((c) => !victimHand.some((h) => cardEquals(h, c)));
  })();
  const isTonjCard = useCallback(
    (card: CardType) =>
      tonjHighlightCards?.some((c) => cardEquals(c, card)) ?? false,
    [tonjHighlightCards],
  );

  const interaction = useCardInteraction(state, legalMoves, animateAndMove, isTonjCard);
  const { handleDragStart, handleDragEnd, handleDragOver, handleDrop } = useDragAndDrop(
    state, legalMovesRef, legalMoves, animateAndMove, (c) => interaction.setSelectedCard(c),
  );

  /** Hide card at source or destination while it's flying (avoids instant appearance at dest) */
  const hiddenByAnimation = useCallback(
    (card: CardType) => flyingCards.some((fc) => cardEq(fc.card, card)),
    [flyingCards],
  );

  // Shared prop bundles for PlayerArea and CenterArea
  const sharedProps = {
    hiddenByAnimation,
    renderDraggableCard: interaction.renderDraggableCard,
    handleCardClick: interaction.handleCardClick,
    handleDragStart,
    zoneClass: interaction.zoneClass,
    dropProps: interaction.dropProps,
    wasteDropProps: interaction.wasteDropProps,
    handleDragOver,
    handleDrop,
    isTonjCard,
  };

  return (
    <div className="game-board" ref={boardRef} onDragEnd={handleDragEnd} onClick={interaction.handleBoardClick}>
        {isTonjEvent && <div className="game-tonj-banner">TONJ! Turn stolen.</div>}
        {notification && <div className="game-notification">{notification}</div>}

        <div className="game-table">
        {/* Opponent area */}
        <PlayerArea
          state={state}
          playerIdx={1}
          isMe={myIndex === 1}
          timeLeft={timeLeft}
          canIDraw={canIDraw}
          reserveBlocks={reserveBlocks}
          onReserveBlocked={handleReserveBlocked}
          onMove={onMove}
          {...sharedProps}
        />

        {/* Center: houses + foundations */}
        <CenterArea state={state} flyingCards={flyingCards} cardEq={cardEq} {...sharedProps} />

        {/* My area */}
        <PlayerArea
          state={state}
          playerIdx={0}
          isMe={myIndex === 0}
          timeLeft={timeLeft}
          canIDraw={canIDraw}
          reserveBlocks={reserveBlocks}
          onReserveBlocked={handleReserveBlocked}
          onMove={onMove}
          {...sharedProps}
        />
      </div>

      <div className="game-actions">
        {canIDraw && (
          <button
            className="game-btn game-btn-draw"
            onClick={() => { playCardDraw(); onMove(moveDrawFromHand()); }}
          >
            Draw
          </button>
        )}
        {canIDiscard && me?.staged_hand && (
          <button
            className="game-btn game-btn-discard"
            onClick={() => { playCardDiscard(); onMove(moveDiscardToWaste(me.staged_hand!)); }}
          >
            Discard to Waste
          </button>
        )}
        {!connected && <span className="game-disconnected">Connecting...</span>}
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
