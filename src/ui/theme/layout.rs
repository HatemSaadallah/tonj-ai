pub const LAYOUT: &str = r#"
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
.text-center { text-align: center; }
.w-full { width: 100%; }
button { border: none; cursor: pointer; transition: transform 120ms ease, filter 120ms ease; }
button:hover { transform: translateY(-1px); filter: brightness(1.05); }
select, input { color: #f8fafc; }
.card-chip { transition: transform 120ms ease, box-shadow 120ms ease; }
.card-chip:hover { transform: translateY(-2px); box-shadow: 0 6px 18px rgba(15,23,42,0.4); }
.stack { position: relative; height: 110px; }
.stack-card { position: absolute; width: 68px; height: 96px; border-radius: 10px; background: linear-gradient(145deg, #1f2937, #0b1220); border: 1px solid rgba(148,163,184,0.15); }
.stack-card:nth-child(2) { transform: translate(8px, 6px); }
.stack-card:nth-child(3) { transform: translate(16px, 12px); }
"#;
