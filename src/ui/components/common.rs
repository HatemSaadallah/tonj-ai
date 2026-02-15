use leptos::*;

#[component]
pub fn SectionTitle(label: &'static str) -> impl IntoView {
    view! {
        <div class="flex items-center justify-between">
            <h3 class="text-sm text-slate-300">{label}</h3>
        </div>
    }
}
