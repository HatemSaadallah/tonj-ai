#!/bin/bash
# Deploy Tonj to EC2 via rsync + SSH
# Usage: ./scripts/deploy-to-ec2.sh <ec2-ip>
# Requires: tonj-deploy-key.pem in project root

set -e

EC2_IP=${1:?Usage: $0 <ec2-ip>}
KEY="${KEY:-./tonj-deploy-key.pem}"

if [ ! -f "$KEY" ]; then
  echo "Key not found: $KEY"
  exit 1
fi

SSH_OPTS="-i $KEY -o StrictHostKeyChecking=no -o ConnectTimeout=30 -o ServerAliveInterval=10 -o ServerAliveCountMax=3 -4"

echo "Waiting for SSH..."
for i in 1 2 3 4 5 6 7 8 9 10; do
  if ssh $SSH_OPTS ubuntu@$EC2_IP "echo ok" 2>/tmp/tonj-ssh-err; then
    echo "SSH ready"
    break
  fi
  if [ $i -eq 1 ]; then
    echo "  First attempt failed: $(cat /tmp/tonj-ssh-err)"
  fi
  echo "  attempt $i/10..."
  sleep 10
done

if ! ssh $SSH_OPTS ubuntu@$EC2_IP "echo ok" 2>/dev/null; then
  echo "SSH never became ready. Check: instance running, security group allows port 22, key is correct, IP is current."
  exit 1
fi

echo "Syncing project..."
rsync -avz -e "ssh $SSH_OPTS" \
  --exclude 'node_modules' \
  --exclude 'target' \
  --exclude '.git' \
  --exclude 'frontend/node_modules' \
  --exclude 'ai-service/data' \
  --exclude 'ai-service/__pycache__' \
  --exclude '*.pem' \
  ./ ubuntu@$EC2_IP:~/tonj-ai/

echo "Running deploy on EC2..."
ssh $SSH_OPTS ubuntu@$EC2_IP 'bash -s' << 'REMOTE'
set -e
cd ~/tonj-ai

# Install Docker if not present
if ! command -v docker &>/dev/null; then
  echo "Installing Docker..."
  sudo apt-get update
  sudo apt-get install -y ca-certificates curl gnupg
  sudo install -m 0755 -d /etc/apt/keyrings
  curl -fsSL https://download.docker.com/linux/ubuntu/gpg | sudo gpg --dearmor -o /etc/apt/keyrings/docker.gpg
  sudo chmod a+r /etc/apt/keyrings/docker.gpg
  echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.gpg] https://download.docker.com/linux/ubuntu $(. /etc/os-release && echo "$VERSION_CODENAME") stable" | sudo tee /etc/apt/sources.list.d/docker.list > /dev/null
  sudo apt-get update
  sudo apt-get install -y docker-ce docker-ce-cli containerd.io docker-compose-plugin
  sudo usermod -aG docker ubuntu
  echo "Docker installed. Re-run deploy to continue (or log out/in for docker group)."
  exit 0
fi

# Ensure .env exists
if [ ! -f .env ]; then
  cp .env.example .env
fi
# Set COOKIE_SECRET if it's still the default
if grep -q 'COOKIE_SECRET=dev-only-secret' .env 2>/dev/null; then
  COOKIE=$(openssl rand -base64 32 | tr -d '/+=' | head -c 43)
  sed -i "s|COOKIE_SECRET=.*|COOKIE_SECRET=$COOKIE|" .env
  echo "Set COOKIE_SECRET"
fi
sed -i 's|COOKIE_SECURE=.*|COOKIE_SECURE=false|' .env

# Deploy (use sudo - new install may not have docker group yet)
sudo docker compose -f docker-compose.prod.yml up -d --build

echo "Deploy complete!"
REMOTE

echo "Done! App: http://$EC2_IP:3000"
