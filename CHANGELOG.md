# Changelog

## [Unreleased]

### Added

- `--events <file>` on `eventindex-api` and `eventindex-mcp`: list the scheduled events in a JSON or CSV file, with absolute dates, instead of the demo surfaces, and report the file's sha256 at start-up (#90).
- Example: hold hedge orders above a notional threshold for human sign-off with closegate's tool-call gate (#86).

### Fixed

- The portfolio view and CRR dashboard no longer report hard-coded or generated numbers: `hedge_ratio`, CRR and the hedged-versus-unhedged comparison are computed from each position's payout against the exposure that names its surface, `hedged_exposure`, `unhedged_exposure` and `reduction_amount` mean what their names say, `hedge_cost` is the positions' cost basis instead of an assumed 2%, `win_rate` and `avg_hold_time_hours` are `null` until trade history is stored, and `crr_trend` is empty instead of a synthetic series (#31).
