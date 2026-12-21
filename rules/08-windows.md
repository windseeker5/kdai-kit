---
os: win32
---
## Windows

- Give shell commands as PowerShell in ```powershell blocks, not bash-only syntax.
- Python virtual environments live in `venv/`; activate with `venv\Scripts\Activate.ps1`.
- In Python, use `pathlib` or Windows paths (`r"C:\..."`); Git-Bash paths like `/c/Users/...` don't work with Python file I/O.
