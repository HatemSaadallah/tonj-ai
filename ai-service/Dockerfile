# Use CPU-only torch for smaller image (~500MB vs ~2GB with CUDA)
FROM python:3.12-slim

WORKDIR /app
COPY requirements.txt .

# CPU-only torch first (much smaller than CUDA build)
RUN pip install --no-cache-dir torch --index-url https://download.pytorch.org/whl/cpu
# Other deps (exclude torch from requirements to avoid reinstall)
RUN grep -v "^torch" requirements.txt > /tmp/req.txt && pip install --no-cache-dir -r /tmp/req.txt

COPY . .
EXPOSE 3003
CMD ["uvicorn", "main:app", "--host", "0.0.0.0", "--port", "3003"]
