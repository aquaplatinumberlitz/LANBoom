# Nexon Crazy Arcade Items Database Snapshot

Archived snapshot used by [`tools/recover_kr_sysitem_map.py`](../recover_kr_sysitem_map.py) to recover 1-to-1 KR 00967 `CSysItem` `(field_56, field_68, field_80)` mappings (`2,752 / 2,757` = `99.8%`).

- **Archive:** `nexon_ca_items_db.tar.xz` (`3.4 MB`, deterministic `tar --sort=name`)
- **SHA-256:** `0aa50f4c5dea732ff6749e3a78a7758c3029fda8e314c52b6ea892abd9e44734`
- **Source:** `Soopoolleaf/Crazy-Arcade-Items-Database` (`ca_items_compl.sql`, `2,307,574` bytes) + official Nexon CDN PNG icons (`nexon_png_cache/`, `2,261` PNGs, HTTP 200)
- **Archived:** 2026-12-25

## Note
Runtime server (`boom-server`) does **not** need this archive — the recovered mappings are already compiled into `rust/crates/kr-wire/src/kr00967/f4_shop_mypage/kr_sysitem_map.rs` and tracked in `tools/kr_sysitem_recovered_map.json`.

## Re-run recovery from archive
```bash
mkdir -p local/research/nexon_db
tar -xJf tools/assets/nexon_ca_items_db.tar.xz -C local/research/nexon_db
python3 tools/recover_kr_sysitem_map.py \
  --include-hidden \
  --sql local/research/nexon_db/ca_items_compl.sql \
  --cache local/research/nexon_db/nexon_png_cache
```
