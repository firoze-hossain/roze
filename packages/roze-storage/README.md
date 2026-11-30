# Roze Storage Engine — Segmented 16MB WAL Architecture (`roze-storage`)

High-performance, crash-resilient storage engine and Write-Ahead Logging (WAL) subsystem for the Roze programming language.

## Architecture Highlights

1. **Segmented WAL Naming Convention**:
   - Canonical 8-digit zero-padded naming: `wal_%08d.log` (e.g. `wal_00000001.log`, `wal_00000002.log`).
   - Monotonically increasing segment sequence numbers mapped directly to global Log Sequence Numbers (LSNs).
   - Fast bi-directional sequence parsing and formatting.

2. **Continuous WAL Segment Rotation**:
   - Fixed-size segment boundaries (standard 16MB = `16,777,216` bytes, or configurable per workload).
   - Seamless boundary rotation: records that exceed the remaining capacity of the active segment trigger continuous rotation without record truncation or data corruption.
   - Sealed segments are atomically closed and registered in the completed segments manifest.

3. **Background Segment Pre-Allocation**:
   - Eliminates filesystem block allocation latency and filesystem fragmentation during latency-critical write paths.
   - When segment $N$ becomes active, the engine pre-allocates segment $N+1$ on disk, formatted with valid header magic and zeroed blocks.
   - Segment rotation is an instantaneous file handle switch to the pre-allocated segment.

4. **`wal_keep_segments` Retention & Point-in-Time Archiving**:
   - Strict retention policy: retains the most recent $N$ segments (`wal_keep_segments`) for crash recovery and replication streaming.
   - Segments exceeding the retention window are cleanly transitioned to archiving for Point-In-Time Recovery (PITR) or recycled.

5. **Crash Recovery & Transaction Replay**:
   - Deterministic forward log replay verifying record magic, sequence integrity, and CRC32 checksums.
   - Reconstructs committed transaction state and safely discards uncommitted transactions after crash recovery.

6. **Memory-Mapped 4KB Page Buffer Pool & LRU-2 Cache (`roze-storage.buffer_pool`)**:
   - 4KB (`4096`-byte) slotted page layout with tuple insert, read, tombstone delete, and compaction.
   - Pinned frame tracking (`pin_count > 0` prevents eviction) and concurrent shared/exclusive page latching (`PageLatch`).
   - Scan-resistant LRU-2 (`K=2`) backward K-distance replacer protecting hot pages from sequential one-time scans.
   - Watermark-driven dirty page flush daemon with `msync` backing store persistence.
