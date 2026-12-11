## Problem Description
Phase 5F review Card 3: parse_image_data_hint allocates Vec::with_capacity(data_arr.len()) and copies all bytes before checking data_arr.len() < required_len or capping rowstride/extraction to required_len.

## Reproduction Steps
1. Inspect `components/notifications`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/notifications`
