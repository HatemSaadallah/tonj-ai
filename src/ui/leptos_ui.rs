use crate::ui::pages::{dashboard::DashboardPage, login::LoginPage, match_screen::MatchScreenPage};
use crate::ui::theme::global_css;
use leptos::*;
use leptos_meta::*;
use leptos_router::*;

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    view! {
        <Html lang="en" />
        <Title text="Tonj" />
        <Style>{global_css()}</Style>
        <div class="bg-slate-900 text-white min-h-screen hero">
            <Router>
                <main class="max-w-6xl mx-auto p-6">
                    <Routes>
                        <Route path="/" view=DashboardPage />
                        <Route path="/login" view=LoginPage />
                        <Route path="/match/:id" view=MatchScreenPage />
                    </Routes>
                </main>
            </Router>
        </div>
    }
}
