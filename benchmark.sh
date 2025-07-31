#!/bin/bash

DB_PATH="companies.db"
QUERY="SELECT count(id) FROM companies;"
RUST_BIN="./target/release/codecrafters-sqlite"

echo "Benchmarking: $QUERY"
echo "Using database: $DB_PATH"
echo

# SQLite3 benchmark
echo "===> sqlite3:"
(time sqlite3 "$DB_PATH" "$QUERY" > /dev/null) 2>&1

echo

# Rust binary benchmark
echo "===> codecrafters-sqlite (Rust):"
(time RUST_BACKTRACE=1 "$RUST_BIN" "$DB_PATH" "$QUERY" > /dev/null) 2>&1
