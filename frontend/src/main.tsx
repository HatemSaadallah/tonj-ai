import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
// Cascade order matters: design tokens and primitives first, then page layout, then social chrome.
import '@/styles/index.css';
import '@/styles/pages.css';
import '@/styles/parlour-social.css';
import App from '@/App';

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
