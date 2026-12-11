#!/bin/bash
# Deploy Tonj to an EC2 host via rsync + SSH.
# Usage: ./scripts/deploy-to-ec2.sh <ec2-ip>
#
# Environment:
#   KEY          SSH private key (default: ~/.ssh/tonj-deploy-key.pem)
#   SSH_USER     default: ubuntu
#   LOCAL_BUILD  1 = build images on this machine and stream them to the host
#                instead of compiling Rust on the (small) server.
#
# The server's .env is created on first deploy and never overwritten afterwards.

set -euo pipefail

EC2_IP="${1:?Usage: $0 <ec2-ip>}"
KEY="${KEY:-$HOME/.ssh/tonj-deploy-key.pem}"
SSH_USER="${SSH_USER:-ubuntu}"
LOCAL_BUILD="${LOCAL_BUILD:-0}"
REMOTE="$SSH_USER@$EC2_IP"

if [ ! -f "$KEY" ]; then
  echo "Key not found: $KEY (set KEY=/path/to/key.pem)" >&2
  exit 1
fi

cd "$(dirname "${BASH_SOURCE[0]}")/.."

SSH_OPTS=(-i "$KEY" -o StrictHostKeyChecking=accept-new -o ConnectTimeout=30
  -o ServerAliveInterval=10 -o ServerAliveCountMax=3 -4)
# rsync -e takes one string; quote the key path for paths with spaces.
RSYNC_RSH="ssh -i '$KEY' -o StrictHostKeyChecking=accept-new -o ConnectTimeout=30 -o ServerAliveInterval=10 -o ServerAliveCountMax=3 -4"

echo "Waiting for SSH..."
SSH_READY=0
for attempt in $(seq 1 10); do
  if ssh "${SSH_OPTS[@]}" "$REMOTE" true; then
    SSH_READY=1
    break
  fi
  echo "  attempt $attempt/10 failed, retrying in 10s..."
  sleep 10
done
if [ "$SSH_READY" != 1 ]; then
  echo "SSH never became ready. Check: instance running, security group allows your IP on port 22, key is correct, IP is current." >&2
  exit 1
fi

echo "Syncing project..."
# .env.example is included before the .env.* exclude so the server can
# bootstrap its own .env. Local .env files and keys never leave this machine.
rsync -az -e "$RSYNC_RSH" \
  --include '.env.example' \
  --exclude '.env' \
  --exclude '.env.*' \
  --exclude '*.pem' \
  --exclude '.git' \
  --exclude 'target' \
  --exclude 'node_modules' \
  --exclude 'frontend/node_modules' \
  --exclude 'frontend/dist' \
  --exclude 'ai-service/data' \
  --exclude 'ai-service/__pycache__' \
  --exclude '__pycache__' \
  --exclude '.venv' \
  ./ "$REMOTE:~/tonj-ai/"

echo "Preparing host..."
ssh "${SSH_OPTS[@]}" "$REMOTE" 'bash -s' <<'PREPARE'
set -euo pipefail
cd ~/tonj-ai

if ! command -v docker >/dev/null 2>&1; then
  echo "Installing Docker..."
  sudo apt-get update
  sudo apt-get install -y ca-certificates curl gnupg
  sudo install -m 0755 -d /etc/apt/keyrings
  curl -fsSL https://download.docker.com/linux/ubuntu/gpg | sudo gpg --dearmor --yes -o /etc/apt/keyrings/docker.gpg
  sudo chmod a+r /etc/apt/keyrings/docker.gpg
  echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.gpg] https://download.docker.com/linux/ubuntu $(. /etc/os-release && echo "$VERSION_CODENAME") stable" | sudo tee /etc/apt/sources.list.d/docker.list > /dev/null
  sudo apt-get update
  sudo apt-get install -y docker-ce docker-ce-cli containerd.io docker-compose-plugin
  sudo usermod -aG docker "$USER"
fi

if [ ! -f .env ]; then
  umask 077
  cp .env.example .env
  COOKIE_SECRET_VALUE="$(openssl rand -base64 48 | tr -d '\n')"
  sed -i \
    -e "s|^COOKIE_SECRET=.*|COOKIE_SECRET=${COOKIE_SECRET_VALUE}|" \
    -e "s|^MONGO_URI=.*|MONGO_URI=mongodb://mongodb:27017|" \
    .env
  echo "Created .env with a random COOKIE_SECRET. Edit it for BASE_URL, COOKIE_SECURE, OAuth."
elif grep -q '^COOKIE_SECRET=dev-only-secret' .env; then
  COOKIE_SECRET_VALUE="$(openssl rand -base64 48 | tr -d '\n')"
  sed -i "s|^COOKIE_SECRET=.*|COOKIE_SECRET=${COOKIE_SECRET_VALUE}|" .env
  echo "Replaced the placeholder COOKIE_SECRET in .env."
fi

if ! grep -q '^COOKIE_SECURE=true' .env; then
  echo "NOTE: COOKIE_SECURE is not true. Set COOKIE_SECURE=true and BASE_URL=https://... once HTTPS is up."
fi
PREPARE

if [ "$LOCAL_BUILD" = 1 ]; then
  echo "Building images locally..."
  docker build --target runtime -t tonj-app:latest .
  docker build -t tonj-ai:latest ai-service
  echo "Streaming images to the host..."
  docker save tonj-app:latest tonj-ai:latest | gzip | ssh "${SSH_OPTS[@]}" "$REMOTE" 'gunzip | sudo docker load'
  BUILD_FLAG="--no-build"
else
  BUILD_FLAG="--build"
fi

echo "Starting the stack..."
# sudo: a fresh Docker install has not applied the docker group to this session.
# shellcheck disable=SC2029  # $BUILD_FLAG is meant to expand locally
ssh "${SSH_OPTS[@]}" "$REMOTE" \
  "cd ~/tonj-ai && sudo docker compose -f docker-compose.prod.yml up -d $BUILD_FLAG && sudo docker compose -f docker-compose.prod.yml ps"

echo "Deploy complete. The app listens on 127.0.0.1:3000 on the host;"
echo "serve it over HTTPS with Caddy or Nginx (DEPLOY.md). To check it before that:"
echo "  ssh -i '$KEY' -L 3000:127.0.0.1:3000 $REMOTE   then open http://localhost:3000"
