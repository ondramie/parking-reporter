default:
    @just --list

up:
    docker compose up -d
    @echo "Waiting for database..."
    @until docker compose exec -T db psql -U parking -d parking -c "SELECT 1" > /dev/null 2>&1; do sleep 1; done
    sqlx migrate run
    cargo run

dev:
    cargo run

migrate:
    sqlx migrate run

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
