FROM python:3.12-slim
ENV PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1
RUN useradd --create-home --uid 1000 pilot
WORKDIR /app
COPY requirements.txt .
RUN pip install --no-cache-dir --only-binary=:all: -r requirements.txt
COPY acoustics.py app.py fixtures.json ./space/
USER pilot
EXPOSE 7860
CMD ["uvicorn", "space.app:app", "--host", "0.0.0.0", "--port", "7860", "--no-access-log", "--no-proxy-headers", "--lifespan", "off", "--limit-concurrency", "8"]
