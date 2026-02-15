pub const COLORS: &str = r#"
:root { color-scheme: dark; }
body { margin: 0; font-family: "Inter", system-ui, -apple-system, sans-serif; }
a { color: inherit; text-decoration: none; }
.bg-slate-900 { background: #0b1020; }
.text-white { color: #f8fafc; }
.text-slate-300 { color: #cbd5f5; }
.text-slate-400 { color: #94a3b8; }
.text-slate-200 { color: #e2e8f0; }
.border { border: 1px solid rgba(51, 65, 85, 0.6); }
.border-slate-700 { border-color: rgba(51, 65, 85, 0.9); }
.bg-emerald-600 { background: #059669; color: white; }
.bg-sky-600 { background: #0284c7; color: white; }
.bg-rose-600 { background: #e11d48; color: white; }
.bg-slate-700 { background: #334155; color: white; }
.bg-amber-500\/20 { background: rgba(245, 158, 11, 0.2); }
.border-amber-500 { border-color: #f59e0b; }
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
"#;
