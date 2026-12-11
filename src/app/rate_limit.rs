//! Token-bucket rate limiting keyed by endpoint and client IP.

use axum::http::HeaderMap;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::time::Instant;

/// Above this many tracked keys, idle (fully refilled) buckets are dropped.
const MAX_BUCKETS: usize = 10_000;

#[derive(Debug, Clone, Copy)]
pub enum Endpoint {
    Register,
    Login,
    CreateMatch,
}

impl Endpoint {
    fn as_str(self) -> &'static str {
        match self {
            Endpoint::Register => "register",
            Endpoint::Login => "login",
            Endpoint::CreateMatch => "create_match",
        }
    }

    /// Bucket key such as `login:203.0.113.7`.
    pub fn key(self, ip: IpAddr) -> String {
        format!("{}:{}", self.as_str(), ip)
    }
}

#[derive(Debug, Clone)]
struct TokenBucket {
    tokens: f64,
    last_refill: Instant,
}

impl TokenBucket {
    /// Tokens the bucket holds at `now` after refilling since `last_refill`.
    fn tokens_at(&self, now: Instant, refill_per_second: f64, capacity: f64) -> f64 {
        let elapsed = now
            .saturating_duration_since(self.last_refill)
            .as_secs_f64();
        (self.tokens + elapsed * refill_per_second).min(capacity)
    }
}

#[derive(Debug, Clone)]
pub struct RateLimiter {
    buckets: HashMap<String, TokenBucket>,
    capacity: f64,
    refill_per_second: f64,
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new(10.0, 0.2)
    }
}

impl RateLimiter {
    pub fn new(capacity: f64, refill_per_second: f64) -> Self {
        Self {
            buckets: HashMap::new(),
            capacity,
            refill_per_second,
        }
    }

    pub fn allow(&mut self, key: &str) -> bool {
        self.allow_at(key, Instant::now())
    }

    /// Spend one token from `key`'s bucket at time `now`, if one is available.
    pub fn allow_at(&mut self, key: &str, now: Instant) -> bool {
        if self.buckets.len() >= MAX_BUCKETS && !self.buckets.contains_key(key) {
            self.prune(now);
        }
        let capacity = self.capacity;
        let refill_per_second = self.refill_per_second;
        let bucket = self.buckets.entry(key.to_string()).or_insert(TokenBucket {
            tokens: capacity,
            last_refill: now,
        });
        bucket.tokens = bucket.tokens_at(now, refill_per_second, capacity);
        bucket.last_refill = now;
        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            true
        } else {
            false
        }
    }

    pub fn tracked_keys(&self) -> usize {
        self.buckets.len()
    }

    /// Drop buckets that have refilled completely: forgetting them changes nothing.
    /// If every bucket is still in use, drop the one with the most tokens left, so
    /// clients that are already throttled stay throttled.
    fn prune(&mut self, now: Instant) {
        let full: Vec<String> = self
            .buckets
            .iter()
            .filter(|(_, bucket)| {
                bucket.tokens_at(now, self.refill_per_second, self.capacity) >= self.capacity
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in full {
            self.buckets.remove(&key);
        }
        if self.buckets.len() < MAX_BUCKETS {
            return;
        }
        let least_limited = self
            .buckets
            .iter()
            .max_by(|(_, a), (_, b)| {
                let tokens = |bucket: &TokenBucket| {
                    bucket.tokens_at(now, self.refill_per_second, self.capacity)
                };
                tokens(a).total_cmp(&tokens(b))
            })
            .map(|(key, _)| key.clone());
        if let Some(key) = least_limited {
            self.buckets.remove(&key);
        }
    }
}

/// The client's IP. `X-Forwarded-For` is only believed when the TCP peer is a
/// loopback or private address (a local reverse proxy); a public client could
/// otherwise forge the header to dodge its rate limit. The proxy appends the
/// address it saw, so only the last entry is trustworthy; earlier ones come
/// from the client.
pub fn client_ip(headers: &HeaderMap, peer: Option<SocketAddr>) -> Option<IpAddr> {
    let peer_ip = peer.map(|addr| addr.ip());
    let peer_is_proxy = peer_ip.is_none_or(is_local_proxy);
    if peer_is_proxy {
        if let Some(forwarded) = last_forwarded_ip(headers) {
            return Some(forwarded);
        }
    }
    peer_ip
}

fn last_forwarded_ip(headers: &HeaderMap) -> Option<IpAddr> {
    let value = headers.get("x-forwarded-for")?.to_str().ok()?;
    value.rsplit(',').next()?.trim().parse().ok()
}

fn is_local_proxy(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private(),
        IpAddr::V6(v6) => {
            let unique_local = (v6.segments()[0] & 0xfe00) == 0xfc00;
            v6.is_loopback()
                || unique_local
                || v6
                    .to_ipv4_mapped()
                    .is_some_and(|v4| is_local_proxy(IpAddr::V4(v4)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn bucket_allows_capacity_then_blocks() {
        let mut limiter = RateLimiter::new(3.0, 1.0);
        let now = Instant::now();
        assert!((0..3).all(|_| limiter.allow_at("k", now)));
        assert!(!limiter.allow_at("k", now));
    }

    #[test]
    fn sub_second_waits_still_refill() {
        let mut limiter = RateLimiter::new(1.0, 2.0);
        let start = Instant::now();
        assert!(limiter.allow_at("k", start));
        assert!(!limiter.allow_at("k", start));
        // 0.6 s × 2 tokens/s = 1.2 tokens; whole-second truncation would give 0.
        assert!(limiter.allow_at("k", start + Duration::from_millis(600)));
    }

    #[test]
    fn frequent_requests_accumulate_fractional_refill() {
        let mut limiter = RateLimiter::new(1.0, 0.5);
        let start = Instant::now();
        assert!(limiter.allow_at("k", start));
        assert!(!limiter.allow_at("k", start + Duration::from_millis(900)));
        assert!(!limiter.allow_at("k", start + Duration::from_millis(1_800)));
        assert!(limiter.allow_at("k", start + Duration::from_millis(2_100)));
    }

    #[test]
    fn keys_are_independent() {
        let mut limiter = RateLimiter::new(1.0, 0.0);
        let now = Instant::now();
        let login_a = Endpoint::Login.key(ip("198.51.100.1"));
        let login_b = Endpoint::Login.key(ip("198.51.100.2"));
        let register_a = Endpoint::Register.key(ip("198.51.100.1"));
        assert!(limiter.allow_at(&login_a, now));
        assert!(!limiter.allow_at(&login_a, now));
        assert!(limiter.allow_at(&login_b, now));
        assert!(limiter.allow_at(&register_a, now));
        assert_eq!(login_a, "login:198.51.100.1");
    }

    #[test]
    fn idle_buckets_are_pruned_when_the_map_is_full() {
        let mut limiter = RateLimiter::new(1.0, 1.0);
        let start = Instant::now();
        for i in 0..MAX_BUCKETS {
            limiter.allow_at(&format!("k{i}"), start);
        }
        assert_eq!(limiter.tracked_keys(), MAX_BUCKETS);
        limiter.allow_at("fresh", start + Duration::from_secs(5));
        assert_eq!(limiter.tracked_keys(), 1);
    }

    #[test]
    fn map_never_grows_past_the_limit_under_attack() {
        let mut limiter = RateLimiter::new(1.0, 0.0);
        let now = Instant::now();
        for i in 0..(MAX_BUCKETS + 50) {
            limiter.allow_at(&format!("k{i}"), now);
        }
        assert!(limiter.tracked_keys() <= MAX_BUCKETS);
    }

    #[test]
    fn forwarded_for_from_a_local_proxy_uses_the_address_it_appended() {
        let mut headers = HeaderMap::new();
        // The client forged the first entry; the proxy appended the real address.
        headers.insert("x-forwarded-for", "1.2.3.4, 203.0.113.9".parse().unwrap());
        let proxy: SocketAddr = "127.0.0.1:5555".parse().unwrap();
        assert_eq!(client_ip(&headers, Some(proxy)), Some(ip("203.0.113.9")));
    }

    #[test]
    fn throttled_clients_stay_throttled_when_the_map_is_full() {
        let mut limiter = RateLimiter::new(2.0, 0.0);
        let now = Instant::now();
        assert!(limiter.allow_at("attacker", now));
        assert!(limiter.allow_at("attacker", now));
        assert!(!limiter.allow_at("attacker", now));
        // Other keys still have 1 token remaining, so pruning evicts them before the throttled attacker.
        for i in 0..(MAX_BUCKETS + 50) {
            limiter.allow_at(&format!("k{i}"), now);
        }
        assert!(!limiter.allow_at("attacker", now));
    }

    #[test]
    fn forwarded_for_is_ignored_from_a_public_peer() {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", "203.0.113.9".parse().unwrap());
        let peer: SocketAddr = "198.51.100.4:4000".parse().unwrap();
        assert_eq!(client_ip(&headers, Some(peer)), Some(ip("198.51.100.4")));
    }

    #[test]
    fn peer_address_is_used_without_forwarded_for() {
        let peer: SocketAddr = "10.1.2.3:4000".parse().unwrap();
        assert_eq!(
            client_ip(&HeaderMap::new(), Some(peer)),
            Some(ip("10.1.2.3"))
        );
        assert_eq!(client_ip(&HeaderMap::new(), None), None);
    }
}
