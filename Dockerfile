FROM node:24-bookworm-slim AS frontend
WORKDIR /build
COPY package*.json ./
RUN npm ci --ignore-scripts
COPY frontend ./frontend
COPY web ./web
RUN npm run build

FROM rust:1-bookworm AS backend
WORKDIR /build
COPY Cargo.toml Cargo.lock .env.example ./
COPY src ./src
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libssl3 && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=backend /build/target/release/mail-sentinel-rust /usr/local/bin/mail-sentinel
COPY --from=frontend /build/web ./web
ENV BIND=0.0.0.0:8000 DB_PATH=/data/app.db
EXPOSE 8000
CMD ["mail-sentinel"]
