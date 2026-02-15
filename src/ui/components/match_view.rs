use crate::domain::rules::GameState;
use crate::ui::components::common::SectionTitle;
use leptos::*;

pub fn render_match(state: GameState) -> impl IntoView {
    let me = &state.players[0];
    let opp = &state.players[1];
    let foundations = state.foundations.clone();
    let turn_label = format!("Turn: Player {} ({:?})", state.turn_player + 1, state.phase);
    let legal = state.legal_moves(state.turn_player);
    view! {
        <div class="space-y-4">
            <p class="text-sm text-slate-300">{turn_label}</p>
            <div class="rounded-xl table p-4 space-y-4">
                <div class="flex items-center justify-between">
                    <div class="glow rounded-lg">
                        <LegalMoves moves=legal />
                    </div>
                    <Foundations foundations=foundations />
                </div>
                <div class="grid gap-4 md:grid-cols-2">
                    <div class="rounded-lg panel p-4 space-y-2">
                        <h2 class="text-lg font-semibold">"Player 1"</h2>
                        <Zone label="Hand" cards=me.hand.clone() />
                        <Zone label="Fire" cards=me.fire.clone() />
                        <Houses houses=me.houses.clone() />
                    </div>
                    <div class="rounded-lg panel p-4 space-y-2">
                        <h2 class="text-lg font-semibold">"Player 2"</h2>
                        <Zone label="Hand" cards=opp.hand.clone() />
                        <Zone label="Fire" cards=opp.fire.clone() />
                        <Houses houses=opp.houses.clone() />
                    </div>
                </div>
            </div>
        </div>
    }
}

#[component]
fn Zone(label: &'static str, cards: Vec<crate::domain::rules::Card>) -> impl IntoView {
    view! {
        <div>
            <SectionTitle label=label />
            <div class="flex flex-wrap gap-2 mt-2">
                <For
                    each=move || cards.clone()
                    key=|card| format!("{:?}{:?}{}", card.suit, card.rank, card.deck_id)
                    children=move |card| view! {
                        <span class="rounded border border-slate-700 px-2 py-1 text-xs chip card-chip">
                            {format!("{:?} {:?}", card.rank, card.suit)}
                        </span>
                    }
                />
            </div>
        </div>
    }
}

#[component]
fn Houses(houses: [Vec<crate::domain::rules::Card>; 4]) -> impl IntoView {
    let houses = houses.into_iter().enumerate().collect::<Vec<_>>();
    view! {
        <div>
            <SectionTitle label="Houses" />
            <div class="grid grid-cols-2 gap-2">
                <For
                    each=move || houses.clone()
                    key=|(idx, _)| *idx
                    children=move |(_, house)| view! {
                        <div class="rounded border border-slate-700 p-2 card">
                            <For
                                each=move || house.clone()
                                key=|card| format!("{:?}{:?}{}", card.suit, card.rank, card.deck_id)
                                children=move |card| view! {
                                    <span class="mr-1 text-xs">
                                        {format!("{:?} {:?}", card.rank, card.suit)}
                                    </span>
                                }
                            />
                        </div>
                    }
                />
            </div>
        </div>
    }
}

#[component]
fn Foundations(foundations: Vec<crate::domain::rules::Foundation>) -> impl IntoView {
    let items = foundations.into_iter().enumerate().collect::<Vec<_>>();
    view! {
        <div class="rounded-lg panel p-3">
            <SectionTitle label="Foundations" />
            <div class="grid grid-cols-2 gap-2 mt-2">
                <For
                    each=move || items.clone()
                    key=|(idx, _)| *idx
                    children=move |(_, foundation)| view! {
                        <div class="rounded border border-slate-700 p-2 text-xs card">
                            <p>{format!("Suit: {:?}", foundation.suit)}</p>
                            <p>{format!("Cards: {}", foundation.cards.len())}</p>
                        </div>
                    }
                />
            </div>
        </div>
    }
}

#[component]
fn LegalMoves(moves: Vec<crate::domain::rules::Move>) -> impl IntoView {
    view! {
        <div class="rounded-lg panel p-3">
            <SectionTitle label="Legal Moves" />
            <For
                each=move || moves.clone()
                key=|mv| format!("{:?}", mv)
                children=move |mv| view! { <p class="text-xs text-slate-300">{format!("{:?}", mv)}</p> }
            />
        </div>
    }
}
