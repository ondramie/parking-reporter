# CLAUDE.md

## Code Style Preferences

### Comments
- No comments unless explaining non-obvious logic
- No boilerplate comments like "// Constructor" or "// Import dependencies"
- No TODO comments without a specific task
- If comments are necessary, use lowercase

### Scripts
- No shell scripts (.sh) by default
- Prefer Makefiles, Justfiles, or Cargo commands
- If a script is necessary, ask first

### Code Generation
- Keep code succinct
- No line wrapping in code (let editor handle it)
- No unnecessary abstractions
- Prefer flat over nested
- One thing per file when reasonable
- Avoid over-engineering for hypothetical future needs

### Rust Specific
- Use `?` operator, not verbose match statements
- Derive macros over manual implementations
- No dead code or unused imports
- Use `anyhow` for applications, `thiserror` for libraries

### Naming
- Clear names over short names
- No Hungarian notation
- No prefixes like `I` for interfaces or `_` for private

### Dependencies
- Prefer well-maintained crates
- Check for async compatibility before adding
- No vendoring unless necessary

### General
- Always use APIs over UI/dashboard when possible
- Configuration should be code, not manual steps
