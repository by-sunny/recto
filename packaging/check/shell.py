import os
import subprocess


class Failure(Exception):
    pass


def powershell(script, seconds=60):
    environment = {key: value for key, value in os.environ.items() if key.upper() != "PSMODULEPATH"}
    speaks_utf8 = "try { [Console]::OutputEncoding = New-Object Text.UTF8Encoding $false } catch {}; "
    command = ["powershell", "-NoProfile", "-NonInteractive", "-Command", speaks_utf8 + script]
    done = subprocess.run(
        command, capture_output=True, encoding="utf-8", errors="replace", timeout=seconds, env=environment
    )
    if done.returncode:
        raise Failure(f"PowerShell failed: {done.stderr.strip()}")
    return done.stdout
