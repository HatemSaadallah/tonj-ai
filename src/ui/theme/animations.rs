pub const ANIMATIONS: &str = r#"
.pulse { animation: pulse 1.6s ease-in-out infinite; }
.tonj-overlay { position: relative; overflow: hidden; animation: tonj-pop 420ms ease-out; }
.tonj-overlay::after { content: ""; position: absolute; inset: -120%; background: radial-gradient(circle, rgba(251,191,36,0.4), transparent 60%); animation: tonj-sweep 1.2s ease-out; }
@keyframes tonj-pop { 0% { transform: scale(0.9); opacity: 0; } 100% { transform: scale(1); opacity: 1; } }
@keyframes tonj-sweep { 0% { transform: translateX(-30%) translateY(-20%); opacity: 0; } 40% { opacity: 1; } 100% { transform: translateX(30%) translateY(20%); opacity: 0; } }
@keyframes pulse { 0%, 100% { box-shadow: 0 0 0 0 rgba(14,165,233,0.35); } 50% { box-shadow: 0 0 0 8px rgba(14,165,233,0.0); } }
"#;
