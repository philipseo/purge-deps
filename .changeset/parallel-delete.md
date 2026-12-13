---
"purge-deps": patch
---

Delete up to four matches at once. Deleting eight `node_modules` folders of 360 MB each went from 3.9 to 2.2 seconds on macOS. The `Deleting` lines can now come in any order, and `Failed to delete` lines come after all deletes finish.
