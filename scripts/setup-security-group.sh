#!/bin/bash
# One-time setup: create key pair and security group
# Usage: AWS_PROFILE=your-aws-profile ./scripts/setup-security-group.sh

set -e

REGION=${AWS_REGION:-us-east-1}
KEY_NAME="tonj"

# Create key pair (save .pem - you need it to SSH)
if ! aws ec2 describe-key-pairs --key-names $KEY_NAME --region $REGION 2>/dev/null; then
  aws ec2 create-key-pair --key-name $KEY_NAME --query 'KeyMaterial' --output text --region $REGION > tonj-deploy-key.pem
  chmod 400 tonj-deploy-key.pem
  echo "Saved tonj-deploy-key.pem - keep it safe!"
else
  echo "Key $KEY_NAME already exists - use your existing .pem"
fi

# Create security group
aws ec2 create-security-group --group-name tonj-sg --description "Tonj game" --region $REGION 2>/dev/null || true
SG_ID=$(aws ec2 describe-security-groups --filters Name=group-name,Values=tonj-sg --query 'SecurityGroups[0].GroupId' --output text --region $REGION)

# Allow SSH, HTTP, HTTPS
aws ec2 authorize-security-group-ingress --group-id $SG_ID --protocol tcp --port 22 --cidr 0.0.0.0/0 --region $REGION 2>/dev/null || true
aws ec2 authorize-security-group-ingress --group-id $SG_ID --protocol tcp --port 80 --cidr 0.0.0.0/0 --region $REGION 2>/dev/null || true
aws ec2 authorize-security-group-ingress --group-id $SG_ID --protocol tcp --port 443 --cidr 0.0.0.0/0 --region $REGION 2>/dev/null || true
aws ec2 authorize-security-group-ingress --group-id $SG_ID --protocol tcp --port 3000 --cidr 0.0.0.0/0 --region $REGION 2>/dev/null || true

echo "Security group: $SG_ID"
echo "Run: AWS_PROFILE=your-aws-profile ./scripts/launch-ec2.sh"
