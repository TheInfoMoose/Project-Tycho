## Problem Description
Phase 2 review Finding 8 (origin: coder). In virtual_input.rs:91-96,309-357: Request::AxisSource initializes pending_axis with AxisFrame::new(0), and subsequent Axis/AxisDiscrete/AxisStop requests reuse the existing AxisFrame without updating time, delivering wl_pointer.axis events with time=0.

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
