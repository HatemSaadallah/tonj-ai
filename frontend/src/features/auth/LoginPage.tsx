import { useEffect, useState } from 'react';
import type { FormEvent } from 'react';
import { Link, useNavigate, useSearchParams } from 'react-router-dom';
import { errorMessage, getAuthProviders, googleAuthUrl, login, register } from '@/services/api';
import { BrandCrestIcon, ParlourBrand } from '@/shared/components/ParlourBrand';

type AuthTab = 'signin' | 'register';

const MIN_PASSWORD_LENGTH = 8;
const EMAIL_PATTERN = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

const OAUTH_ERROR_MESSAGES: Record<string, string> = {
  access_denied: 'Google sign-in was cancelled.',
  oauth_failed: 'Google sign-in failed. Please try again.',
  invalid_state: 'Your sign-in session expired. Please try again.',
};

function oauthErrorMessage(code: string | null): string | null {
  if (!code) return null;
  return OAUTH_ERROR_MESSAGES[code] ?? `Sign-in failed: ${code.replace(/_/g, ' ')}`;
}

function validate(tab: AuthTab, email: string, password: string, confirm: string): string | null {
  if (!EMAIL_PATTERN.test(email)) return 'Please enter a valid email address.';
  if (!password) return 'Please enter your password.';
  if (tab === 'register') {
    if (password.length < MIN_PASSWORD_LENGTH) {
      return `Password must be at least ${MIN_PASSWORD_LENGTH} characters.`;
    }
    if (password !== confirm) return 'Passwords do not match.';
  }
  return null;
}

function GoogleIcon() {
  return (
    <svg className="auth-google-icon" viewBox="0 0 24 24" aria-hidden="true">
      <path
        fill="#4285F4"
        d="M22.56 12.25c0-.78-.07-1.53-.2-2.25H12v4.26h5.92c-.26 1.37-1.04 2.53-2.21 3.31v2.77h3.57c2.08-1.92 3.28-4.74 3.28-8.09z"
      />
      <path
        fill="#34A853"
        d="M12 23c2.97 0 5.46-.98 7.28-2.66l-3.57-2.77c-.98.66-2.23 1.06-3.71 1.06-2.86 0-5.29-1.93-6.16-4.53H2.18v2.84C3.99 20.53 7.7 23 12 23z"
      />
      <path
        fill="#FBBC05"
        d="M5.84 14.09c-.22-.66-.35-1.36-.35-2.09s.13-1.43.35-2.09V7.07H2.18C1.43 8.55 1 10.22 1 12s.43 3.45 1.18 4.93l2.85-2.22.81-.62z"
      />
      <path
        fill="#EA4335"
        d="M12 5.38c1.62 0 3.06.56 4.21 1.64l3.15-3.15C17.45 2.09 14.97 1 12 1 7.7 1 3.99 3.47 2.18 7.07l3.66 2.84c.87-2.6 3.3-4.53 6.16-4.53z"
      />
    </svg>
  );
}

export function LoginPage() {
  const navigate = useNavigate();
  const [searchParams] = useSearchParams();
  const [tab, setTab] = useState<AuthTab>('signin');
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [confirm, setConfirm] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);
  const [googleEnabled, setGoogleEnabled] = useState(false);
  const oauthError = oauthErrorMessage(searchParams.get('error'));

  useEffect(() => {
    let cancelled = false;
    getAuthProviders().then(
      (providers) => {
        if (!cancelled) setGoogleEnabled(providers.google);
      },
      () => {
        if (!cancelled) setGoogleEnabled(false);
      },
    );
    return () => {
      cancelled = true;
    };
  }, []);

  const switchTab = (next: AuthTab) => {
    setTab(next);
    setFormError(null);
  };

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    const trimmedEmail = email.trim();
    const invalid = validate(tab, trimmedEmail, password, confirm);
    if (invalid) {
      setFormError(invalid);
      return;
    }
    setFormError(null);
    setSubmitting(true);
    try {
      if (tab === 'signin') {
        await login(trimmedEmail, password);
      } else {
        await register(trimmedEmail, password);
      }
      navigate('/');
    } catch (err) {
      setFormError(errorMessage(err, 'Something went wrong. Please try again.'));
    } finally {
      setSubmitting(false);
    }
  };

  const shownError = formError ?? oauthError;
  const submitLabel = tab === 'signin' ? 'Sign In' : 'Create Account';

  return (
    <div className="page-shell">
      <header className="parlour-nav">
        <ParlourBrand />

        <Link to="/" className="parlour-pill parlour-pill-ghost">
          ← Back to Lobby
        </Link>
      </header>

      <main className="auth-stage">
        <div className="auth-card">
          <div className="auth-header">
            <div className="auth-crest" aria-hidden="true">
              <BrandCrestIcon />
            </div>
            <h1 className="auth-title">Enter the Parlour</h1>
            <p className="auth-subtitle">
              {tab === 'signin'
                ? 'Sign in to keep your seat and challenge friends across tables.'
                : 'Create an account to track your games and join private tables.'}
            </p>
          </div>

          <div className="auth-tabs" role="tablist" aria-label="Account">
            <button
              type="button"
              role="tab"
              aria-selected={tab === 'signin'}
              className={`auth-tab ${tab === 'signin' ? 'auth-tab-active' : ''}`}
              onClick={() => switchTab('signin')}
            >
              Sign In
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={tab === 'register'}
              className={`auth-tab ${tab === 'register' ? 'auth-tab-active' : ''}`}
              onClick={() => switchTab('register')}
            >
              Create Account
            </button>
          </div>

          {shownError && (
            <div className="parlour-alert" role="alert">
              <span>{shownError}</span>
            </div>
          )}

          <form onSubmit={handleSubmit} className="auth-form" noValidate>
            <div className="field-group">
              <label htmlFor="auth-email" className="field-label">
                Email
              </label>
              <input
                id="auth-email"
                type="email"
                autoComplete="email"
                placeholder="you@example.com"
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                className="auth-input"
                required
              />
            </div>

            <div className="field-group">
              <label htmlFor="auth-password" className="field-label">
                Password
              </label>
              <input
                id="auth-password"
                type="password"
                autoComplete={tab === 'signin' ? 'current-password' : 'new-password'}
                placeholder={tab === 'register' ? 'At least 8 characters' : 'Enter your password'}
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                className="auth-input"
                required
              />
            </div>

            {tab === 'register' && (
              <div className="field-group">
                <label htmlFor="auth-confirm" className="field-label">
                  Confirm Password
                </label>
                <input
                  id="auth-confirm"
                  type="password"
                  autoComplete="new-password"
                  placeholder="Re-enter your password"
                  value={confirm}
                  onChange={(e) => setConfirm(e.target.value)}
                  className="auth-input"
                  required
                />
              </div>
            )}

            <button
              type="submit"
              disabled={submitting}
              className="parlour-btn parlour-btn-emerald parlour-btn-full"
            >
              {submitting ? 'Please wait…' : submitLabel}
            </button>
          </form>

          {googleEnabled && (
            <>
              <div className="auth-divider">or</div>
              <a href={googleAuthUrl} className="auth-google-btn">
                <GoogleIcon />
                Sign in with Google
              </a>
            </>
          )}
        </div>

        <Link to="/" className="auth-guest-link">
          Continue as Guest →
        </Link>
      </main>
    </div>
  );
}
