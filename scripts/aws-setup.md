# AWS profile setup

Run this once on your machine. Credentials stay in `~/.aws/credentials`, never in the repo:

```bash
aws configure --profile <your-profile>
```

Enter when prompted:
- AWS Access Key ID
- AWS Secret Access Key
- Region: `us-east-1` (or your region)

Then, in the shell you run the scripts from:

```bash
export AWS_PROFILE=<your-profile>
./scripts/setup-security-group.sh   # key pair -> ~/.ssh/tonj-deploy-key.pem, SG with SSH from your IP only
./scripts/launch-ec2.sh             # t3.small, prints the public IP
./scripts/deploy-to-ec2.sh <ip>
```

The scripts fall back to the `default` profile when `AWS_PROFILE` is unset.

Script settings (all optional):

| Variable | Used by | Default |
|---|---|---|
| `AWS_REGION` | setup, launch | `us-east-1` |
| `KEY_OUT` | setup | `~/.ssh/tonj-deploy-key.pem` (must be outside the repo) |
| `SSH_CIDR` | setup | your current public IP `/32` |
| `INSTANCE_TYPE` | launch | `t3.small` |
| `KEY` | deploy | `~/.ssh/tonj-deploy-key.pem` |
| `LOCAL_BUILD=1` | deploy | off; builds images locally instead of on the server |

If your IP changes, re-run `SSH_CIDR=<new-ip>/32 ./scripts/setup-security-group.sh` and remove the
old rule in the EC2 console.
