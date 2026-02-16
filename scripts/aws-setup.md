# AWS profile setup (your-aws-profile)

**Run this once on your machine** – credentials stay in `~/.aws/credentials`, never in the repo:

```bash
aws configure --profile your-aws-profile
```

Enter when prompted:
- AWS Access Key ID
- AWS Secret Access Key  
- Region: `us-east-1` (or your region)

Then:

```bash
export AWS_PROFILE=your-aws-profile
```
