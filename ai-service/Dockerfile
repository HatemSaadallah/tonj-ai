# Build context is ai-service/ (see ai-service/.dockerignore): models/ and data/
# stay out of the image. Models and difficulty profiles are mounted at runtime:
#   ./ai-service/models     -> /app/models       (read-only)
#   ./assets/ai_profiles    -> /app/ai_profiles  (read-only, AI_PROFILES_DIR)
FROM python:3.12-slim

ENV PYTHONDONTWRITEBYTECODE=1 \
    PYTHONUNBUFFERED=1 \
    PIP_NO_CACHE_DIR=1 \
    AI_PROFILES_DIR=/app/ai_profiles

# CPU-only PyTorch: ~500 MB instead of ~2 GB for the CUDA build.
ARG TORCH_VERSION=2.5.1

WORKDIR /app
COPY requirements.txt .
RUN pip install "torch==${TORCH_VERSION}" --index-url https://download.pytorch.org/whl/cpu \
    && grep -v '^torch' requirements.txt > /tmp/requirements-no-torch.txt \
    && pip install -r /tmp/requirements-no-torch.txt \
    && rm /tmp/requirements-no-torch.txt

RUN useradd -r -u 10001 -d /app -s /usr/sbin/nologin tonj \
    && mkdir -p /app/models /app/ai_profiles

COPY --chown=root:root . .

USER tonj
EXPOSE 3003
HEALTHCHECK --interval=30s --timeout=5s --start-period=60s --retries=3 \
    CMD python -c "import urllib.request; urllib.request.urlopen('http://127.0.0.1:3003/healthz', timeout=3)" || exit 1
CMD ["uvicorn", "main:app", "--host", "0.0.0.0", "--port", "3003"]
