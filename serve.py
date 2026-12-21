#!/usr/bin/python3
"""Serve Studio on loopback and the private LAN over HTTPS."""

import ipaddress
import socket
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent
if str(REPO) not in sys.path:
    sys.path.insert(0, str(REPO))


def lan_address():
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe:
        try:
            probe.connect(("192.0.2.1", 9))
            address = probe.getsockname()[0]
        except OSError:
            return None
    try:
        ip = ipaddress.IPv4Address(address)
    except ValueError:
        return None
    return address if ip.is_private and not ip.is_loopback else None


def main():
    args = sys.argv[1:]
    if not any(arg == "--bind" or arg.startswith("--bind=") for arg in args):
        lan = lan_address()
        args = ["--bind", "127.0.0.1"]
        if lan:
            args += ["--bind", lan]
        else:
            print(
                "No private LAN address found; serving loopback only.",
                file=sys.stderr,
            )
        args += sys.argv[1:]
    from studio.serve import main as serve

    serve(args)


if __name__ == "__main__":
    main()
