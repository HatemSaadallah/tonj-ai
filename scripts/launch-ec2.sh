#!/bin/bash
# Launch a cheap EC2 instance for Tonj.
# Usage: AWS_PROFILE=<your-profile> ./scripts/launch-ec2.sh
# Run setup-security-group.sh first (creates the key pair and tonj-sg).
#
# Environment:
#   AWS_PROFILE    AWS CLI profile (default: default)
#   AWS_REGION     region (default: us-east-1)
#   INSTANCE_TYPE  default t3.small

set -euo pipefail

export AWS_PROFILE="${AWS_PROFILE:-default}"
REGION="${AWS_REGION:-us-east-1}"
# t3.micro = 1 vCPU, 1 GB: too small for Docker + PyTorch + MongoDB.
# t3.small = 2 vCPU, 2 GB: enough to run Tonj, not to compile it (see DEPLOY.md).
INSTANCE_TYPE="${INSTANCE_TYPE:-t3.small}"

AMI="$(aws ec2 describe-images \
  --owners 099720109477 \
  --filters "Name=name,Values=ubuntu/images/hvm-ssd/ubuntu-jammy-22.04-amd64-server-*" "Name=state,Values=available" \
  --query 'sort_by(Images, &CreationDate)[-1].ImageId' \
  --output text \
  --region "$REGION")"

SG_ID="$(aws ec2 describe-security-groups --filters Name=group-name,Values=tonj-sg \
  --query 'SecurityGroups[0].GroupId' --output text --region "$REGION" 2>/dev/null || true)"
if [ -z "$SG_ID" ] || [ "$SG_ID" = "None" ]; then
  echo "Security group tonj-sg not found. Run ./scripts/setup-security-group.sh first." >&2
  exit 1
fi

echo "Launching $INSTANCE_TYPE in $REGION (AMI: $AMI, SG: $SG_ID)..."

INSTANCE_ID="$(aws ec2 run-instances \
  --image-id "$AMI" \
  --instance-type "$INSTANCE_TYPE" \
  --key-name "tonj" \
  --security-group-ids "$SG_ID" \
  --tag-specifications 'ResourceType=instance,Tags=[{Key=Name,Value=tonj}]' \
  --block-device-mappings '[{"DeviceName":"/dev/sda1","Ebs":{"VolumeSize":30,"VolumeType":"gp3"}}]' \
  --metadata-options 'HttpTokens=required,HttpEndpoint=enabled' \
  --region "$REGION" \
  --query 'Instances[0].InstanceId' \
  --output text)"

echo "Instance: $INSTANCE_ID. Waiting for it to run..."
aws ec2 wait instance-running --instance-ids "$INSTANCE_ID" --region "$REGION"
PUBLIC_IP="$(aws ec2 describe-instances --instance-ids "$INSTANCE_ID" --region "$REGION" \
  --query 'Reservations[0].Instances[0].PublicIpAddress' --output text)"

echo "Public IP: $PUBLIC_IP"
echo "Next: ./scripts/deploy-to-ec2.sh $PUBLIC_IP"
