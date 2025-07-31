#!/bin/bash

DB_PATH="companies.db"
QUERY="SELECT id, name FROM companies WHERE country = 'eritrea'  "
RUST_BIN="./target/release/codecrafters-sqlite"

echo "📦 Building Rust binary..."
cargo build --release

echo
echo "🔍 Benchmarking: $QUERY"
echo "📁 Using database: $DB_PATH"
echo

# SQLite3 benchmark
echo "===> sqlite3 benchmark (time):"
(time sqlite3 "$DB_PATH" "$QUERY" > /dev/null) 2>&1

echo
echo "===> sqlite3 syscall profile (strace -c):"
strace -c sqlite3 "$DB_PATH" "$QUERY" > /dev/null

echo
# Rust binary benchmark
echo "===> codecrafters-sqlite (Rust) benchmark (time):"
(time RUST_BACKTRACE=1 "$RUST_BIN" "$DB_PATH" "$QUERY" > /dev/null) 2>&1

echo
echo "===> codecrafters-sqlite (Rust) syscall profile (strace -c):"
RUST_BACKTRACE=1 strace -c "$RUST_BIN" "$DB_PATH" "$QUERY" > /dev/null
