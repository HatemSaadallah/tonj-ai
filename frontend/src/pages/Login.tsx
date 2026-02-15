import { Link } from 'react-router-dom';

export function Login() {
  return (
    <section className="space-y-4">
      <h1 className="text-2xl font-bold">Anonymous Mode</h1>
      <p>Authentication is optional. A guest id is created automatically.</p>
      <div className="space-y-2">
        <p className="text-sm text-slate-300">Optional: POST /api/auth/register or /api/auth/login</p>
        <Link to="/" className="text-sky-400 hover:underline">Go to dashboard</Link>
      </div>
    </section>
  );
}
