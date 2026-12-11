#!/bin/bash
# One-time setup: create the EC2 key pair and the tonj-sg security group.
# Usage: AWS_PROFILE=<your-profile> ./scripts/setup-security-group.sh
#
# Environment:
#   AWS_PROFILE  AWS CLI profile (default: default)
#   AWS_REGION   region (default: us-east-1)
#   KEY_OUT      where to save the private key; must be outside the repo
#                (default: ~/.ssh/tonj-deploy-key.pem)
#   SSH_CIDR     who may SSH in (default: this machine's public IP /32)

set -euo pipefail

export AWS_PROFILE="${AWS_PROFILE:-default}"
REGION="${AWS_REGION:-us-east-1}"
KEY_NAME="tonj"
SG_NAME="tonj-sg"
KEY_OUT="${KEY_OUT:-$HOME/.ssh/tonj-deploy-key.pem}"

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
KEY_OUT_ABS="$(realpath -m "$KEY_OUT")"
case "$KEY_OUT_ABS" in
  "$REPO_ROOT"/*)
    echo "KEY_OUT ($KEY_OUT_ABS) is inside the repo. Keep private keys out of git, e.g. KEY_OUT=~/.ssh/tonj-deploy-key.pem" >&2
    exit 1
    ;;
esac

if [ -z "${SSH_CIDR:-}" ]; then
  MY_IP="$(curl -fsS --max-time 10 https://checkip.amazonaws.com | tr -d '[:space:]')"
  if ! [[ "$MY_IP" =~ ^[0-9]{1,3}(\.[0-9]{1,3}){3}$ ]]; then
    echo "Could not detect your public IPv4 address. Set SSH_CIDR=<ip>/32 explicitly." >&2
    exit 1
  fi
  SSH_CIDR="$MY_IP/32"
fi

echo "Profile: $AWS_PROFILE  Region: $REGION  SSH allowed from: $SSH_CIDR"

# Key pair: AWS only returns the private key once, at creation.
if aws ec2 describe-key-pairs --key-names "$KEY_NAME" --region "$REGION" >/dev/null 2>&1; then
  echo "Key pair '$KEY_NAME' already exists in AWS."
  if [ ! -f "$KEY_OUT_ABS" ]; then
    echo "  No private key at $KEY_OUT_ABS. Point KEY at your existing .pem when deploying," >&2
    echo "  or delete the key pair in AWS and re-run this script to create a new one." >&2
  fi
else
  if [ -e "$KEY_OUT_ABS" ]; then
    echo "$KEY_OUT_ABS already exists; refusing to overwrite it. Move it or set KEY_OUT." >&2
    exit 1
  fi
  mkdir -p "$(dirname "$KEY_OUT_ABS")"
  chmod 700 "$(dirname "$KEY_OUT_ABS")"
  (
    umask 077
    aws ec2 create-key-pair --key-name "$KEY_NAME" --query 'KeyMaterial' --output text \
      --region "$REGION" > "$KEY_OUT_ABS"
  )
  chmod 400 "$KEY_OUT_ABS"
  echo "Saved private key to $KEY_OUT_ABS (mode 400)."
fi

SG_ID="$(aws ec2 describe-security-groups --filters "Name=group-name,Values=$SG_NAME" \
  --query 'SecurityGroups[0].GroupId' --output text --region "$REGION")"
if [ -z "$SG_ID" ] || [ "$SG_ID" = "None" ]; then
  SG_ID="$(aws ec2 create-security-group --group-name "$SG_NAME" --description "Tonj game" \
    --query 'GroupId' --output text --region "$REGION")"
  echo "Created security group $SG_ID"
fi

# Adds an ingress rule; an already-existing identical rule is fine.
allow() {
  local port="$1" cidr="$2" out
  if ! out="$(aws ec2 authorize-security-group-ingress --group-id "$SG_ID" --protocol tcp \
      --port "$port" --cidr "$cidr" --region "$REGION" 2>&1)"; then
    if ! grep -q 'InvalidPermission.Duplicate' <<<"$out"; then
      echo "$out" >&2
      exit 1
    fi
  fi
  echo "  allow tcp/$port from $cidr"
}

# Removes a rule left by older versions of this script, if present.
revoke_if_present() {
  local port="$1" cidr="$2"
  if aws ec2 revoke-security-group-ingress --group-id "$SG_ID" --protocol tcp \
      --port "$port" --cidr "$cidr" --region "$REGION" >/dev/null 2>&1; then
    echo "  revoked tcp/$port from $cidr"
  fi
}

echo "Configuring $SG_ID:"
revoke_if_present 22 0.0.0.0/0
revoke_if_present 3000 0.0.0.0/0
allow 22 "$SSH_CIDR"
# The app listens on 127.0.0.1:3000; Caddy/Nginx serves it publicly on 80/443.
allow 80 0.0.0.0/0
allow 443 0.0.0.0/0

echo "Security group: $SG_ID"
echo "Next: AWS_PROFILE=$AWS_PROFILE ./scripts/launch-ec2.sh"
