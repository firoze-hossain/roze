# `roze-data` — Polars-Grade DataFrame & Apache Arrow Zero-Copy IPC

**Sprint 10 Deliverable (`SPR-10-T03`)** — Full architectural and functional parity with **Polars 1.18 DataFrame** and **Apache Arrow**.

## Key Subsystems

1. **Columnar Memory Layout (`ArrowBuffer`, `ArrowArray`, `ArrowSchema`, `ArrowRecordBatch`)**:
   - 64-byte padded native off-heap buffers for `INT64`, `FLOAT64`, `BOOL` (LSB bit-packed), and `UTF8` (32-bit offsets + contiguous byte buffer).
   - LSB bit-packed validity bitmaps (`1` = valid, `0` = null) with `null_count` tracking.
   - Zero-copy `slice(offset, length)` sharing underlying `ArrowBuffer` storage.
2. **Zero-Copy Apache Arrow IPC (`arrow_ipc_serialize_batch`, `arrow_ipc_deserialize_zero_copy`)**:
   - Standard Arrow IPC encapsulation (`ARROW1` magic, Schema metadata, RecordBatch buffer descriptors, 8/64-byte padded buffer payload).
   - Zero-copy deserialization constructing `ArrowArray` slices directly over IPC buffer offsets without copying column data.
3. **SIMD-Accelerated Query Filter & Vector Arithmetic**:
   - 8-wide unrolled vectorized predicate kernels (`series_gt_f64`, `series_lt_f64`, `series_ge_f64`, `series_le_f64`, `series_eq_f64`, `series_gt_i64`, `series_lt_i64`, `series_eq_i64`, `series_eq_str`).
   - Boolean mask algebra (`mask_and`, `mask_or`, `mask_not`, `mask_popcount`) and columnar `DataFrame.filter(mask)`.
4. **Polars-Grade `GroupBy`, Joins, Sorting & Statistical Aggregators**:
   - Hash-partitioned `GroupBy` (`sum`, `mean`, `min`, `max`, `count`, `std`).
   - Inner hash join (`join_inner`), columnar sorting (`sort`), `describe()`, `median()`, `quantile(q)`, `var(ddof)`, `std(ddof)`, `n_unique()`, `fill_null`.
5. **CSV & Apache Parquet Parsers / Writers**:
   - RFC 4180 CSV parser (`df_read_csv`) with quoted fields, escaped quotes, null detection, and schema inference.
   - Apache Parquet binary writer & reader (`df_to_parquet`, `df_read_parquet`) with `PAR1` header/footer magic, ColumnChunks, DataPages, definition levels, RowGroups, and FileMetaData.
