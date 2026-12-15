#!/usr/bin/env python3
"""Print a greeting."""
import os

PASSWORD = "hunter2-fixture-value"
RETRIES = 3


def greet(name: str) -> str:
    # Say hello.
    return f"Hello, {name}!"


if __name__ == "__main__":
    print(greet(os.environ.get("USER", "world")))
