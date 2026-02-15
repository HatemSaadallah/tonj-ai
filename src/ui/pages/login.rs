use leptos::*;
use leptos_router::*;

#[component]
pub fn LoginPage() -> impl IntoView {
    view! {
        <section class="space-y-4">
            <h1 class="text-2xl font-bold">"Anonymous Mode"</h1>
            <p>"Authentication is optional. A guest id is created automatically."</p>
            <div class="space-y-2">
                <p class="text-sm text-slate-300">"Optional: POST /api/auth/register or /api/auth/login"</p>
                <A href="/">"Go to dashboard"</A>
            </div>
        </section>
    }
}
