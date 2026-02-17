#!/bin/bash
# Launch a cheap EC2 instance for Tonj
# Usage: AWS_PROFILE=your-aws-profile ./scripts/launch-ec2.sh

set -e

REGION=${AWS_REGION:-us-east-1}
AMI=$(aws ec2 describe-images \
  --owners 099720109477 \
  --filters "Name=name,Values=ubuntu/images/hvm-ssd/ubuntu-jammy-22.04-amd64-server-*" "Name=state,Values=available" \
  --query 'sort_by(Images, &CreationDate)[-1].ImageId' \
  --output text \
  --region $REGION)

# t3.micro = 1 vCPU, 1GB - too small for Docker + PyTorch + MongoDB
# t3.small = 2 vCPU, 2GB - minimal viable for Tonj (~$17/mo)
INSTANCE_TYPE=${INSTANCE_TYPE:-t3.small}

SG_ID=$(aws ec2 describe-security-groups --filters Name=group-name,Values=tonj-sg --query 'SecurityGroups[0].GroupId' --output text --region $REGION 2>/dev/null || true)
if [ -z "$SG_ID" ] || [ "$SG_ID" == "None" ]; then
  echo "Run setup-security-group.sh first to create tonj-sg"
  exit 1
fi

echo "Launching $INSTANCE_TYPE in $REGION (AMI: $AMI, SG: $SG_ID)..."

INSTANCE_ID=$(aws ec2 run-instances \
  --image-id $AMI \
  --instance-type $INSTANCE_TYPE \
  --key-name "tonj" \
  --security-group-ids "$SG_ID" \
  --tag-specifications 'ResourceType=instance,Tags=[{Key=Name,Value=tonj}]' \
  --block-device-mappings '[{"DeviceName":"/dev/sda1","Ebs":{"VolumeSize":30,"VolumeType":"gp3"}}]' \
  --region $REGION \
  --query 'Instances[0].InstanceId' \
  --output text)

echo "Instance: $INSTANCE_ID"
echo "Run 'setup-security-group.sh' first if you haven't created the security group and key pair."
echo "Then: aws ec2 describe-instances --instance-ids $INSTANCE_ID --query 'Reservations[0].Instances[0].PublicIpAddress' --output text"
