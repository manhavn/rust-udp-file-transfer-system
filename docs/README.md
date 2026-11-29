# UDP File Transfer System Documentation

This directory contains the technical design, integration, and deployment documentation for RTK UDP File Transfer.

## Documentation index

1. [Custom UDP protocol specification](protocol_spec.md) — packet formats (`UdpPacket` / `AckPacket`), greedy digit grouping that avoids delimiter byte `255u8`, acknowledgements, and Stop-and-Wait ARQ reliability.
2. [Android integration guide](android_integration.md) — build the Rust `.so` library with `cargo-ndk`, integrate Rust FFI from Kotlin/Java with JNA or JNI, and run transfers on background threads.
3. [Server deployment and cross-compilation](deployment_guide.md) — install as a Linux systemd service, configure UDP/HTTP firewalls, and cross-compile clients for Windows, macOS, and Linux.
4. [System overview](udp_transfer_system.md) — architecture, transport protocol, and integration examples.

The technical documents linked above may still contain Vietnamese text. The project-level [README](../README.md), [desktop README](../client_gui/README.md), and [Android README](../android-app/README.md) are available in English. The original Vietnamese documentation index is retained as [README.vi.md](README.vi.md).
