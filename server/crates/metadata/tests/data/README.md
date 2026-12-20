# Test data for the metadata providers

Responses the providers parse in `tests/providers.rs`, served by a local mock server.

| Directory | How it was made |
|-----------|-----------------|
| `openlibrary/` | **Recorded** from openlibrary.org on 2026-12-20 (Frankenstein, ISBN 9780141439471). Trimmed: `local_id`/`source_records`, long author bios, subject lists. |
| `audnexus/` | **Recorded** from api.audnex.us on 2026-12-20 (ASIN B00FQRCM9O, a Frankenstein audiobook; B017V4IM1G for the series case). Trimmed: rating distributions, summaries cut to 200 characters, chapter list cut to 6. Only facts about the recordings, no audio or cover files. |
| `googlebooks/error_429.json` | **Recorded**: the real answer to an anonymous request (the shared anonymous quota was exhausted). |
| other `googlebooks/` | **Hand-written** to the documented `Volume` resource (<https://developers.google.com/books/docs/v1/reference/volumes>), because every anonymous call returned 429 and there is no key in CI. Volume ids are fake (`fixture-*`). |
| `hardcover/` | **Hand-written** to the documented schema (<https://docs.hardcover.app/api/>): there is no token to record with. Ids are fake. The GraphQL field names (`editions`, `book_series`, `contributions`, `language.code2`) are the part to verify with the `#[ignore]` live test. |

To refresh the recorded ones, fetch the URL the provider module documents and trim by hand.
Never commit anything that contains a key or token.
