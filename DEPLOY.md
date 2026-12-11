# Deploying Tonj

Production runs three containers from `docker-compose.prod.yml`:

| Service | Listens on | Notes |
|---|---|---|
| `app` | `127.0.0.1:3000` on the host | Rust backend + built SPA. Put an HTTPS reverse proxy in front. |
| `ai-service` | internal network only | Python AI; models and profiles mounted read-only. |
| `mongodb` | `127.0.0.1:27017` on the host | Reach it through an SSH tunnel. Optional auth. |

All three have healthchecks; `app` starts only after `mongodb` and `ai-service` are healthy.
Logs rotate at 10 MB × 3 files per container. Memory limits default to 256 MB (app),
768 MB (AI), 512 MB (Mongo), sized for a 2 GB host; override with `APP_MEM_LIMIT`,
`AI_MEM_LIMIT`, `MONGO_MEM_LIMIT` in `.env`.

---

## 1. Production `.env`

On the server, create `.env` next to `docker-compose.prod.yml` (the deploy script does this
on first run and never overwrites it afterwards):

```env
BIND_ADDR=0.0.0.0:3000
MONGO_URI=mongodb://mongodb:27017
MONGO_DB=tonj
COOKIE_SECRET=<paste the output of: openssl rand -base64 48>
COOKIE_SECURE=true
BASE_URL=https://your-domain.com
CORS_ORIGINS=https://your-domain.com
RUST_LOG=info
# Optional: Google sign-in (redirect URI: https://your-domain.com/api/auth/google/callback)
# GOOGLE_CLIENT_ID=...
# GOOGLE_CLIENT_SECRET=...
```

`.env` is read literally: a line like `COOKIE_SECRET=$(openssl rand -base64 32)` stores that
text, not a random value. Run `openssl rand -base64 48` in a shell and paste the result.

`COOKIE_SECURE=true` makes browsers send cookies over HTTPS only, so set it together with
HTTPS (section 4). With `COOKIE_SECURE=true` over plain HTTP, login silently fails.

The compose file sets `BIND_ADDR`, `AI_SERVICE_URL` and `AI_PROFILES_DIR` for the containers
itself.

### Optional: MongoDB authentication

MongoDB is only bound to localhost, but enabling auth adds a second layer. Add to `.env`
**before the first start** (the Mongo image only creates the user when `mongo_data` is empty):

```env
MONGO_INITDB_ROOT_USERNAME=tonj
MONGO_INITDB_ROOT_PASSWORD=<openssl rand -hex 24>
MONGO_URI=mongodb://tonj:<same password>@mongodb:27017/?authSource=admin
```

Use a hex password (as above) so it needs no URL-escaping inside `MONGO_URI`. To enable auth
on an existing deployment, back up first (section 7), then create the user with `mongosh`
and restart with these variables, or restore into a fresh volume.

---

## 2. AWS EC2 with the helper scripts

### Configure an AWS profile (once, on your machine)

```bash
aws configure --profile <your-profile>
export AWS_PROFILE=<your-profile>
```

Credentials stay in `~/.aws/`; never commit them. Details: [scripts/aws-setup.md](scripts/aws-setup.md).

### Create the key pair and security group (once)

```bash
./scripts/setup-security-group.sh
```

- Saves the private key to `~/.ssh/tonj-deploy-key.pem` (mode 400). It refuses a path inside
  the repo; override with `KEY_OUT=...`.
- Opens SSH (22) to your current public IP only (override: `SSH_CIDR=203.0.113.7/32`), and
  80/443 to everyone for the reverse proxy. Port 3000 stays closed; rules from older versions
  of the script that opened 22 or 3000 to `0.0.0.0/0` are removed.

### Launch an instance

```bash
./scripts/launch-ec2.sh        # Ubuntu 22.04, t3.small, 30 GB gp3; prints the public IP
```

`t3.small` (2 vCPU, 2 GB) runs the stack comfortably but struggles to **compile** it: the Rust
release build and the PyTorch install can exhaust memory and leave SSH unresponsive. Build
the images elsewhere (next section) or temporarily use `INSTANCE_TYPE=t3.medium`.

### Deploy

```bash
./scripts/deploy-to-ec2.sh <ec2-ip>
```

The script waits for SSH, rsyncs the repo (never `.env`, `.env.*`, `*.pem`, `.git`, build
output, `node_modules` or training data), installs Docker if missing, creates `.env` with a
random `COOKIE_SECRET` on first deploy, and runs `docker compose up -d`. It uses
`StrictHostKeyChecking=accept-new`: the first connection records the host key, later
mismatches abort. If you replace an instance and reuse its IP, remove the old entry with
`ssh-keygen -R <ip>`.

Then edit the server `.env` for your domain (section 1) and set up HTTPS (section 4).

### Build images off the server

Either option keeps the small instance from compiling Rust:

- **Stream from your machine** (no registry):
  ```bash
  LOCAL_BUILD=1 ./scripts/deploy-to-ec2.sh <ec2-ip>
  ```
  Builds `tonj-app:latest` and `tonj-ai:latest` locally, streams them over SSH with
  `docker save | docker load`, and starts the stack with `--no-build`. The local machine must
  have the same CPU architecture as the instance (x86_64 for t3).

- **Use a registry** (GHCR, ECR, Docker Hub): build and push in CI or locally, set
  `TONJ_APP_IMAGE=ghcr.io/<you>/tonj-app:<tag>` and `TONJ_AI_IMAGE=...` in the server `.env`,
  then on the server:
  ```bash
  sudo docker compose -f docker-compose.prod.yml pull
  sudo docker compose -f docker-compose.prod.yml up -d --no-build
  ```

### Manual setup instead of the scripts

- AMI: Ubuntu 22.04, instance `t3.small` or larger, 20–30 GB disk.
- Security group: SSH (22) from **your IP only**; HTTP (80) and HTTPS (443) from anywhere.
  Do not open 3000 or 27017.
- Install Docker from Docker's apt repository (the same commands as in
  `scripts/deploy-to-ec2.sh`), copy the repo over, create `.env` (section 1), then
  `docker compose -f docker-compose.prod.yml up -d --build`.

### SSH troubleshooting

```bash
ssh -i ~/.ssh/tonj-deploy-key.pem ubuntu@<ec2-ip>
```

- Hangs after connecting: the instance is probably out of memory during a build. Wait a few
  minutes or reboot it (`aws ec2 reboot-instances --instance-ids <id>`), then build off-server.
- Times out: your public IP changed. Re-run `setup-security-group.sh` (it adds your new IP)
  and delete the old rule in the console.

---

## 3. Checking the stack

```bash
sudo docker compose -f docker-compose.prod.yml ps        # all three should be "healthy"
sudo docker compose -f docker-compose.prod.yml logs -f app
curl -fsS http://127.0.0.1:3000/healthz                  # on the server
```

Before HTTPS is set up, you can reach the app through a tunnel:
`ssh -i ~/.ssh/tonj-deploy-key.pem -L 3000:127.0.0.1:3000 ubuntu@<ec2-ip>`, then open
http://localhost:3000.

To publish the app port on all interfaces anyway (testing only, and only if the security
group allows it), set `APP_BIND_PORT=3000` in `.env`.

---

## 4. HTTPS with a reverse proxy

Point a DNS A record for your domain at the instance's public IP (use an Elastic IP so it
survives restarts). WebSocket upgrades must be passed through for the game to work.

### Caddy (recommended: automatic Let's Encrypt certificates)

```bash
sudo apt install -y caddy
sudo tee /etc/caddy/Caddyfile <<'EOF'
your-domain.com {
    encode gzip
    reverse_proxy 127.0.0.1:3000
}
EOF
sudo systemctl reload caddy
```

Caddy obtains and renews the certificate and proxies WebSockets without extra config.

### Nginx + Certbot

```nginx
# /etc/nginx/sites-available/tonj
server {
  listen 80;
  server_name your-domain.com;
  location / {
    proxy_pass http://127.0.0.1:3000;
    proxy_http_version 1.1;
    proxy_set_header Upgrade $http_upgrade;
    proxy_set_header Connection "upgrade";
    proxy_set_header Host $host;
    proxy_set_header X-Real-IP $remote_addr;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
    proxy_read_timeout 1h;
  }
}
```

```bash
sudo apt install -y nginx certbot python3-certbot-nginx
sudo ln -s /etc/nginx/sites-available/tonj /etc/nginx/sites-enabled/
sudo nginx -t && sudo systemctl reload nginx
sudo certbot --nginx -d your-domain.com     # adds the 443 server block and renewal
```

Once HTTPS works, make sure `.env` has `COOKIE_SECURE=true` and
`BASE_URL=https://your-domain.com`, then
`sudo docker compose -f docker-compose.prod.yml up -d` to apply.

---

## 5. Start on boot

`restart: always` restarts crashed containers and brings them back when the Docker daemon
starts, so after a reboot the stack returns on its own. If you prefer an explicit unit:

```bash
sudo tee /etc/systemd/system/tonj.service <<'EOF'
[Unit]
Description=Tonj game stack
Requires=docker.service
After=docker.service

[Service]
Type=oneshot
RemainAfterExit=yes
WorkingDirectory=/home/ubuntu/tonj-ai
ExecStart=/usr/bin/docker compose -f docker-compose.prod.yml up -d --no-build
ExecStop=/usr/bin/docker compose -f docker-compose.prod.yml down

[Install]
WantedBy=multi-user.target
EOF
sudo systemctl enable tonj
```

---

## 6. AI models and profiles

The AI service reads, read-only from the host:

- `ai-service/models/` → `/app/models` (trained network, e.g. `tonj_policy.pt`)
- `assets/ai_profiles/` → `/app/ai_profiles` (`AI_PROFILES_DIR`, difficulty settings)

Both are synced by the deploy script. To update a model, copy it into
`ai-service/models/` on the server and restart the service:

```bash
scp -i ~/.ssh/tonj-deploy-key.pem tonj_policy.pt ubuntu@<ec2-ip>:~/tonj-ai/ai-service/models/
ssh -i ~/.ssh/tonj-deploy-key.pem ubuntu@<ec2-ip> \
  'cd ~/tonj-ai && sudo docker compose -f docker-compose.prod.yml restart ai-service'
```

Without a model the service plays with search and the heuristic only.

---

## 7. MongoDB backups

Dump from inside the container and copy the archive out:

```bash
# on the server
cd ~/tonj-ai
sudo docker compose -f docker-compose.prod.yml exec -T mongodb \
  mongodump --archive --gzip --db tonj > "tonj-$(date +%F).archive.gz"
# with auth enabled, add: --username tonj --password '<password>' --authenticationDatabase admin
```

Copy it off the server (a backup on the same disk is not a backup):

```bash
scp -i ~/.ssh/tonj-deploy-key.pem ubuntu@<ec2-ip>:~/tonj-ai/tonj-*.archive.gz ./backups/
```

Restore:

```bash
sudo docker compose -f docker-compose.prod.yml exec -T mongodb \
  mongorestore --archive --gzip --drop < tonj-2026-01-01.archive.gz
```

For a daily backup, put the `mongodump` line in a script and run it from `cron`, then sync the
archives to S3 (`aws s3 cp`) with a lifecycle rule to expire old ones. EBS snapshots of the
instance volume are a cheap second layer.

### Connecting from your machine

MongoDB is bound to `127.0.0.1` on the server. Use an SSH tunnel (leave it open):

```bash
ssh -L 27017:127.0.0.1:27017 -i ~/.ssh/tonj-deploy-key.pem ubuntu@<ec2-ip>
```

Then point Compass or `mongosh` at `mongodb://localhost:27017` (add credentials if auth is
enabled), database `tonj`. Stop any local MongoDB on 27017 first, or tunnel to another local
port (`-L 27018:127.0.0.1:27017`).

---

## Other platforms

### Any Docker host (VPS)

```bash
git clone <your-repo> && cd tonj-ai
cp .env.example .env    # then edit as in section 1
docker compose -f docker-compose.prod.yml up -d --build
```

Then add Caddy or Nginx as in section 4.

### Railway / Render / Fly.io / DigitalOcean App Platform

- Build the root `Dockerfile` (final stage `runtime`); the platform terminates HTTPS.
- Use a managed MongoDB and set `MONGO_URI`.
- Set `COOKIE_SECRET`, `COOKIE_SECURE=true`, `BASE_URL`, `CORS_ORIGINS`.
- AI: deploy `ai-service/` as a second service and set `AI_SERVICE_URL` to it, or leave
  `AI_SERVICE_URL` unset to use the backend's fallback.
