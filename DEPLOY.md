# Deploying Tonj

## Prerequisites

- Docker and Docker Compose
- A `.env` file (copy from `.env.example`)

---

## Deploy to AWS EC2

### 0. Configure AWS profile (your-aws-profile)

**Run once on your machine** – do not commit credentials:

```bash
aws configure --profile your-aws-profile
```

Enter your Access Key ID and Secret Access Key when prompted. Use `us-east-1` (or your region) as the default region.

### 1. Launch an EC2 instance

**Option A: Use the scripts (quick)**

```bash
export AWS_PROFILE=your-aws-profile
./scripts/setup-security-group.sh   # one-time: creates key + security group
./scripts/launch-ec2.sh             # launches t3.small (30GB disk)
```

**Option B: Manual in AWS Console**

- **AMI:** Ubuntu 22.04
- **Instance type:** `t3.small` (default) or `t3.medium` for heavy builds
- **Storage:** 8–20 GB
- **Security group:** allow inbound:
  - SSH (22) from your IP
  - HTTP (80) from 0.0.0.0/0
  - HTTPS (443) from 0.0.0.0/0 if using SSL
  - Optional: direct app port (3000) for testing before nginx

### 2. Connect and install Docker

```bash
ssh -i tonj-deploy-key.pem ubuntu@<ec2-public-ip>
```

**If SSH hangs** (connection established but no shell):
- Instance may be overloaded during Docker build. Wait 2–5 min or reboot: `aws ec2 reboot-instances --instance-ids <id>`
- Force IPv4: `ssh -4 -i tonj-deploy-key.pem ubuntu@<ip>`
- Skip login scripts: `ssh -t -i tonj-deploy-key.pem ubuntu@<ip> "bash --norc --noprofile"`

```bash
# Update and install Docker
sudo apt update
sudo apt install -y ca-certificates curl gnupg
sudo install -m 0755 -d /etc/apt/keyrings
curl -fsSL https://download.docker.com/linux/ubuntu/gpg | sudo gpg --dearmor -o /etc/apt/keyrings/docker.gpg
sudo chmod a+r /etc/apt/keyrings/docker.gpg
echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.gpg] https://download.docker.com/linux/ubuntu $(. /etc/os-release && echo "$VERSION_CODENAME") stable" | sudo tee /etc/apt/sources.list.d/docker.list > /dev/null
sudo apt update
sudo apt install -y docker-ce docker-ce-cli containerd.io docker-compose-plugin
sudo usermod -aG docker ubuntu
```

Log out and back in (or `newgrp docker`) so the `docker` group takes effect.

### 3. Clone and configure

```bash
cd ~
git clone https://github.com/YOUR_USER/tonj-ai.git
cd tonj-ai
```

```bash
cp .env.example .env
nano .env
```

Set:

```env
BIND_ADDR=0.0.0.0:3000
MONGO_URI=mongodb://mongodb:27017
MONGO_DB=tonj
COOKIE_SECRET=$(openssl rand -base64 32)
COOKIE_SECURE=false
RUST_LOG=info
AI_SERVICE_URL=http://ai-service:3003
```

Use `COOKIE_SECURE=true` only when you serve over HTTPS.

### 4. Build and run

```bash
docker compose -f docker-compose.prod.yml up -d --build
```

Check status:

```bash
docker compose -f docker-compose.prod.yml ps
```

The app is at `http://<ec2-public-ip>:3000`.

### 5. Optional: Nginx reverse proxy (port 80)

```bash
sudo apt install -y nginx
```

Create `/etc/nginx/sites-available/tonj`:

```nginx
server {
  listen 80;
  server_name your-domain.com;  # or ec2-public-ip
  location / {
    proxy_pass http://127.0.0.1:3000;
    proxy_http_version 1.1;
    proxy_set_header Upgrade $http_upgrade;
    proxy_set_header Connection "upgrade";
    proxy_set_header Host $host;
    proxy_set_header X-Real-IP $remote_addr;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
  }
}
```

```bash
sudo ln -s /etc/nginx/sites-available/tonj /etc/nginx/sites-enabled/
sudo nginx -t && sudo systemctl reload nginx
```

Then use `http://<ec2-public-ip>` (no port).

### 6. Auto-start on boot

Docker Compose with `restart: always` already restarts containers if they crash. To bring the stack up after a reboot:

```bash
# Create a systemd service (optional)
sudo tee /etc/systemd/system/tonj.service << 'EOF'
[Unit]
Description=Tonj game stack
Requires=docker.service
After=docker.service

[Service]
Type=oneshot
RemainAfterExit=yes
WorkingDirectory=/home/ubuntu/tonj-ai
ExecStart=/usr/bin/docker compose -f docker-compose.prod.yml up -d
ExecStop=/usr/bin/docker compose -f docker-compose.prod.yml down

[Install]
WantedBy=multi-user.target
EOF

sudo systemctl enable tonj
```

After a reboot, run `sudo systemctl start tonj` or `cd ~/tonj-ai && docker compose -f docker-compose.prod.yml up -d`.

### 7. AI model (optional)

To use the trained policy model, copy `tonj_policy.pt` into the repo:

```bash
mkdir -p ai-service/models
scp -i your-key.pem tonj_policy.pt ubuntu@<ec2-ip>:~/tonj-ai/ai-service/models/
```

Then rebuild: `docker compose -f docker-compose.prod.yml up -d --build`

---

## Connect to MongoDB from local

To use MongoDB Compass, `mongosh`, or other clients against the production DB:

1. **Create an SSH tunnel** (leave this terminal open):
   ```bash
   ssh -L 27017:localhost:27017 -i tonj-deploy-key.pem ubuntu@<EC2_IP>
   ```

2. **Point your local client at** `mongodb://localhost:27017` with database `tonj`.

3. **Restart containers** if you changed `docker-compose.prod.yml` (port mapping):
   ```bash
   ./scripts/deploy-to-ec2.sh <EC2_IP>
   ```

MongoDB is only bound to `127.0.0.1` on the server, so you must use the SSH tunnel.

---

## Production `.env`

Create `.env` from `.env.example` and set:

```env
BIND_ADDR=0.0.0.0:3000
MONGO_URI=mongodb://mongodb:27017
MONGO_DB=tonj
COOKIE_SECRET=<generate-a-long-random-string>
COOKIE_SECURE=true        # set to true for HTTPS
RUST_LOG=info
AI_SERVICE_URL=http://ai-service:3003
```

## Deploy with Docker Compose (single host)

```bash
# Build and start all services
docker compose -f docker-compose.prod.yml up -d --build

# App is at http://localhost:3000
```

## Deploy options by platform

### Fly.io
```bash
# Install flyctl: https://fly.io/docs/hands-on/install-flyctl/
fly launch
# Or use a fly.toml (see below)
```

### Railway / Render / DigitalOcean App Platform
- Connect your Git repo
- Set build command: `docker build -t tonj .`
- Set start command: the default `CMD` in Dockerfile
- Add MongoDB as a managed service or use an external Mongo URI
- Set `MONGO_URI` to your MongoDB connection string
- For AI: either deploy `ai-service` separately or leave `AI_SERVICE_URL` unset (heuristic AI will be used)

### VPS (Ubuntu, etc.)
```bash
# On server
git clone <your-repo>
cd tonj-ai
cp .env.example .env
# Edit .env with production values
docker compose -f docker-compose.prod.yml up -d --build
```

### Reverse proxy (nginx / Caddy)

If you put nginx or Caddy in front:

```nginx
# nginx example
server {
  listen 80;
  server_name your-domain.com;
  location / {
    proxy_pass http://localhost:3000;
    proxy_http_version 1.1;
    proxy_set_header Upgrade $http_upgrade;
    proxy_set_header Connection "upgrade";
    proxy_set_header Host $host;
    proxy_set_header X-Real-IP $remote_addr;
  }
}
```

WebSocket support (`Upgrade` / `Connection`) is required for the game.

## AI models (optional)

To use the trained AI policy, place `tonj_policy.pt` in `ai-service/models/` before building, or mount the models directory:

```yaml
# In docker-compose.prod.yml
volumes:
  - ./ai-service/models:/app/models
```

If the model is missing, the AI falls back to the heuristic.
