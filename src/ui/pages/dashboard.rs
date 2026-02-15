use leptos::*;

#[component]
pub fn DashboardPage() -> impl IntoView {
    let create_mode = create_rw_signal("pvp".to_string());
    let create_difficulty = create_rw_signal("easy".to_string());
    let invite_code = create_rw_signal(String::new());

    view! {
        <section class="space-y-6">
            <div class="flex items-center justify-between">
                <div>
                    <h1 class="text-3xl font-bold">"Tonj Arena"</h1>
                    <p class="text-slate-300">"Jawaker-style 2-player card battles. Pick a mode and jump in."</p>
                </div>
                <div class="pill text-sm text-slate-200">"Guest Mode"</div>
            </div>
            <div class="grid gap-6 md:grid-cols-2">
                <div class="rounded-xl panel p-5 space-y-4">
                    <div class="flex items-center justify-between">
                        <h2 class="text-xl font-semibold">"Create Match"</h2>
                        <div class="chip text-xs text-slate-300 p-2 rounded">"Instant Start"</div>
                    </div>
                    <form method="get" action="/play" class="space-y-3">
                        <div class="flex flex-col gap-2">
                            <label class="text-sm text-slate-300">"Mode"</label>
                            <select
                                name="mode"
                                class="rounded border border-slate-700 bg-slate-900 p-2 text-sm"
                                on:change=move |ev| create_mode.set(event_target_value(&ev))
                            >
                                <option value="pvp">"Player vs Player"</option>
                                <option value="pvai">"Player vs AI"</option>
                            </select>
                        </div>
                        <Show when=move || create_mode.get() == "pvai">
                            <div class="flex flex-col gap-2">
                                <label class="text-sm text-slate-300">"Difficulty"</label>
                                <select
                                    name="difficulty"
                                    class="rounded border border-slate-700 bg-slate-900 p-2 text-sm"
                                    on:change=move |ev| create_difficulty.set(event_target_value(&ev))
                                >
                                    <option value="easy">"Easy"</option>
                                    <option value="medium">"Medium"</option>
                                    <option value="hard">"Hard"</option>
                                    <option value="insane">"Insane"</option>
                                </select>
                            </div>
                        </Show>
                        <button
                            class="rounded bg-emerald-600 px-4 py-2 text-sm font-semibold w-full"
                            type="submit"
                        >
                            "Enter Match"
                        </button>
                    </form>
                </div>
                <div class="rounded-xl panel p-5 space-y-4">
                    <div class="flex items-center justify-between">
                        <h2 class="text-xl font-semibold">"Join Match"</h2>
                        <div class="chip text-xs text-slate-300 p-2 rounded">"Invite Code"</div>
                    </div>
                    <form method="get" action="/join" class="space-y-3">
                        <input
                            class="w-full rounded border border-slate-700 bg-slate-900 p-2 text-sm"
                            placeholder="Invite code"
                            on:input=move |ev| invite_code.set(event_target_value(&ev))
                            name="invite_code"
                        />
                        <button
                            class="rounded bg-sky-600 px-4 py-2 text-sm font-semibold w-full"
                            type="submit"
                        >
                            "Join Match"
                        </button>
                    </form>
                </div>
            </div>
            <div class="rounded-xl card p-5">
                <div class="flex items-center justify-between">
                    <div>
                        <h3 class="text-lg font-semibold">"Quick Tips"</h3>
                        <p class="text-sm text-slate-300">"Aces start foundations. Houses build down with alternating colors. Interrupt with TONJ when possible."</p>
                    </div>
                    <div class="stack">
                        <div class="stack-card"></div>
                        <div class="stack-card"></div>
                        <div class="stack-card"></div>
                    </div>
                </div>
            </div>
        </section>
    }
}
