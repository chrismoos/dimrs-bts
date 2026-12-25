# Codec data

These tables are compiled into the speech codecs, so they must be present when the base station is built. Multi-byte values are little-endian.

| Files | Used by |
|---|---|
| `lpc-vq.bin`, `reflection.bin`, `lag.bin`, `excitation-templates.bin` | The 8 kbit/s codec |
| `dispatch-*.bin`, `postfilter-*.bin` | The 4.2 kbit/s codec |

Each template in `excitation-templates.bin` has 23 bytes. It contains 180 speech bits, most significant bit first, and four padding bits.
