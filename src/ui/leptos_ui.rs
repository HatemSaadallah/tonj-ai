use crate::ui::pages::{dashboard::DashboardPage, login::LoginPage, match_screen::MatchScreenPage};
use leptos::*;
use leptos_meta::*;
use leptos_router::*;

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    view! {
        <Html lang="en" />
        <Title text="Tonj" />
        <Style>
            {r#"
            :root { color-scheme: dark; }
            body { margin: 0; font-family: "Inter", system-ui, -apple-system, sans-serif; }
            a { color: inherit; text-decoration: none; }
            .bg-slate-900 { background: #0b1020; }
            .text-white { color: #f8fafc; }
            .text-slate-300 { color: #cbd5f5; }
            .text-slate-400 { color: #94a3b8; }
            .text-slate-200 { color: #e2e8f0; }
            .text-xs { font-size: 0.75rem; }
            .text-sm { font-size: 0.875rem; }
            .text-lg { font-size: 1.125rem; }
            .text-xl { font-size: 1.25rem; }
            .text-2xl { font-size: 1.5rem; }
            .text-3xl { font-size: 1.875rem; }
            .font-semibold { font-weight: 600; }
            .font-bold { font-weight: 700; }
            .min-h-screen { min-height: 100vh; }
            .max-w-6xl { max-width: 72rem; }
            .mx-auto { margin-left: auto; margin-right: auto; }
            .p-6 { padding: 1.5rem; }
            .p-5 { padding: 1.25rem; }
            .p-4 { padding: 1rem; }
            .p-3 { padding: 0.75rem; }
            .p-2 { padding: 0.5rem; }
            .mt-2 { margin-top: 0.5rem; }
            .mt-4 { margin-top: 1rem; }
            .space-y-6 > * + * { margin-top: 1.5rem; }
            .space-y-4 > * + * { margin-top: 1rem; }
            .space-y-3 > * + * { margin-top: 0.75rem; }
            .space-y-2 > * + * { margin-top: 0.5rem; }
            .grid { display: grid; }
            .grid-cols-2 { grid-template-columns: repeat(2, minmax(0, 1fr)); }
            .gap-2 { gap: 0.5rem; }
            .gap-4 { gap: 1rem; }
            .gap-6 { gap: 1.5rem; }
            .flex { display: flex; }
            .flex-col { flex-direction: column; }
            .flex-wrap { flex-wrap: wrap; }
            .items-center { align-items: center; }
            .justify-between { justify-content: space-between; }
            .rounded { border-radius: 0.375rem; }
            .rounded-lg { border-radius: 0.75rem; }
            .rounded-xl { border-radius: 1rem; }
            .border { border: 1px solid rgba(51, 65, 85, 0.6); }
            .border-slate-700 { border-color: rgba(51, 65, 85, 0.9); }
            .bg-emerald-600 { background: #059669; color: white; }
            .bg-sky-600 { background: #0284c7; color: white; }
            .bg-rose-600 { background: #e11d48; color: white; }
            .bg-slate-700 { background: #334155; color: white; }
            .bg-amber-500\/20 { background: rgba(245, 158, 11, 0.2); }
            .border-amber-500 { border-color: #f59e0b; }
            .text-center { text-align: center; }
            .w-full { width: 100%; }
            button { border: none; cursor: pointer; transition: transform 120ms ease, filter 120ms ease; }
            button:hover { transform: translateY(-1px); filter: brightness(1.05); }
            select, input { color: #f8fafc; }
            .glass { background: rgba(15, 23, 42, 0.7); backdrop-filter: blur(14px); }
            .panel { background: rgba(12, 18, 32, 0.9); border: 1px solid rgba(51, 65, 85, 0.4); }
            .hero { background: radial-gradient(1200px 600px at 10% -20%, rgba(59,130,246,0.25), transparent),
                                 radial-gradient(900px 500px at 90% 0%, rgba(16,185,129,0.18), transparent),
                                 linear-gradient(180deg, #0b1020 0%, #0b1227 60%, #0b1020 100%); }
            .card { background: linear-gradient(160deg, rgba(15,23,42,0.9), rgba(2,6,23,0.95)); border: 1px solid rgba(51,65,85,0.5); }
            .chip { background: rgba(30, 41, 59, 0.8); border: 1px solid rgba(71,85,105,0.6); }
            .deck { width: 68px; height: 96px; border-radius: 10px; background: linear-gradient(145deg, #1e293b, #0f172a); border: 1px solid rgba(148,163,184,0.2); }
            .table { background: radial-gradient(700px 350px at 50% 0%, rgba(16,185,129,0.16), transparent), #0a152b; border: 1px solid rgba(30,41,59,0.9); }
            .pill { padding: 6px 10px; border-radius: 999px; border: 1px solid rgba(100,116,139,0.6); background: rgba(15,23,42,0.7); }
            .glow { box-shadow: 0 0 0 1px rgba(56,189,248,0.2), 0 0 30px rgba(14,165,233,0.25); }
            .card-chip { transition: transform 120ms ease, box-shadow 120ms ease; }
            .card-chip:hover { transform: translateY(-2px); box-shadow: 0 6px 18px rgba(15,23,42,0.4); }
            .stack { position: relative; height: 110px; }
            .stack-card { position: absolute; width: 68px; height: 96px; border-radius: 10px; background: linear-gradient(145deg, #1f2937, #0b1220); border: 1px solid rgba(148,163,184,0.15); }
            .stack-card:nth-child(2) { transform: translate(8px, 6px); }
            .stack-card:nth-child(3) { transform: translate(16px, 12px); }
            .pulse { animation: pulse 1.6s ease-in-out infinite; }
            .tonj-overlay { position: relative; overflow: hidden; animation: tonj-pop 420ms ease-out; }
            .tonj-overlay::after { content: ""; position: absolute; inset: -120%; background: radial-gradient(circle, rgba(251,191,36,0.4), transparent 60%); animation: tonj-sweep 1.2s ease-out; }
            @keyframes tonj-pop { 0% { transform: scale(0.9); opacity: 0; } 100% { transform: scale(1); opacity: 1; } }
            @keyframes tonj-sweep { 0% { transform: translateX(-30%) translateY(-20%); opacity: 0; } 40% { opacity: 1; } 100% { transform: translateX(30%) translateY(20%); opacity: 0; } }
            @keyframes pulse { 0%, 100% { box-shadow: 0 0 0 0 rgba(14,165,233,0.35); } 50% { box-shadow: 0 0 0 8px rgba(14,165,233,0.0); } }
            "#}
        </Style>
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
