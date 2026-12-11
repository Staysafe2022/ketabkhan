# Voice samples that belong to the project

Most models are too large for this repository (they are listed in `../MODELS.sha256`), but a voice
sample is only a few hundred kilobytes, so the project's own voice is kept here.

| File | What it is | Licence |
|---|---|---|
| `seda14.wav` | The app owner's own voice, 5 seconds. The voice «صدای اصلی» in the app. | CC0 (public domain), see `LICENCE.txt` |

The build scripts (`android/build.sh`, `tools/make_app.sh`) copy these files into
`models/parsigo/voices/` if they are not there yet, so a rebuild needs no extra step. Check the copy with
`shasum -a 256 -c MODELS.sha256` (the line for `models/parsigo/voices/seda14.wav`).
