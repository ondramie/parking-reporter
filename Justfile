default:
    @just --list

env := "local"
envfile := ".env." + env

export APP_ENV := env

up:
    docker compose --env-file {{envfile}} up db -d
    @echo "Waiting for database..."
    @until docker compose exec -T db psql -U parking -d parking -c "SELECT 1" > /dev/null 2>&1; do sleep 1; done
    set -a && source {{envfile}} && sqlx migrate run && cargo run

dev:
    cargo run

watch:
    cargo watch -x run

migrate:
    set -a && source {{envfile}} && sqlx migrate run

migrate-add name:
    sqlx migrate add {{name}}

build:
    cargo build

build-release:
    cargo build --release

check:
    cargo clippy -- -D warnings
    cargo fmt --check

fmt:
    cargo fmt

pre-commit: check
    @echo "All checks passed"

db:
    docker compose up -d

db-stop:
    docker compose down

db-logs:
    docker compose logs -f db

db-reset:
    docker compose down -v
    docker compose up -d

tunnel:
    #!/usr/bin/env bash
    docker compose --env-file {{envfile}} up ngrok -d
    echo "Waiting for ngrok..."
    sleep 3
    URL=$(curl -s http://localhost:4040/api/tunnels | grep -o '"public_url":"https://[^"]*"' | head -1 | cut -d'"' -f4)
    sed -i '' "s|^APP_BASE_URL=.*|APP_BASE_URL=$URL|" {{envfile}}
    echo "APP_BASE_URL set to $URL"
