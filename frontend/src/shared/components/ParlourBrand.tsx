import { Link } from 'react-router-dom';

export function BrandCrestIcon() {
  return (
    <svg width="20" height="20" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M12 2L22 12L12 22L2 12L12 2Z"
        strokeWidth="1.5"
        style={{ stroke: 'var(--gold-300)', fill: 'rgba(var(--accent-rgb), 0.14)' }}
      />
      <path
        d="M12 6.2C10.4 8.6 7.8 10.5 7.8 12.6C7.8 14.1 9 15.2 10.4 15.2C11.1 15.2 11.7 14.9 12 14.4C12.3 14.9 12.9 15.2 13.6 15.2C15 15.2 16.2 14.1 16.2 12.6C16.2 10.5 13.6 8.6 12 6.2ZM11.1 14.9L10.2 17.8H13.8L12.9 14.9H11.1Z"
        style={{ fill: 'var(--gold-100)' }}
      />
    </svg>
  );
}

/** The TONJ crest and wordmark at the left of the parlour nav; links home. */
export function ParlourBrand() {
  return (
    <Link to="/" className="parlour-brand" aria-label="Tonj Parlour home">
      <span className="parlour-brand-crest">
        <BrandCrestIcon />
      </span>
      <span className="parlour-brand-text">
        <span className="parlour-brand-name">TONJ</span>
        <span className="parlour-brand-sub">Card Parlour</span>
      </span>
    </Link>
  );
}
