## Problem Description
Phase 4C review F9: components/launcher/src/ui.rs:779-844. EventControllerKey in PropagationPhase::Capture intercepts Return/KP_Enter globally to activate the selected app row even when a category sidebar or footer gtk4::Button has focus. Return Propagation::Proceed when focused widget is a Button.

## Reproduction Steps
1. Inspect `components/launcher`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/launcher`
