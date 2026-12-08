## Problem Description
components/network/src/vpn.rs:224-228: port_str.parse::<u16>() accepts a leading '+' sign (e.g., vpn.example.com:+51820), emitting an Endpoint that wg/getaddrinfo reject at runtime. Require non-empty ASCII digits before parse::<u16>().

## Reproduction Steps
1. Inspect `crates/network`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/network`
