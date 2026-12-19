# ovsb-L Studio (Android)

Pydroid-style app to program in ovsb-L on the phone. Credits: bugsappetit.

- **Editor**: line numbers, auto-indent, symbol bar (Tab, `:`, `->`, `+|`,
  `def`, `repeat`, …), draft autosaved, save/open programs on device.
- **Run ▶**: built-in ovsb-L interpreter (`OvSb.java`, pure Java, mirrors
  the Rust compiler's semantics) — typed `fix` Q16.16, saturating `+| -| *|`,
  `repeat`/`bounded`, `register`/`mmio`, `only`/`gate` profile blocks
  (app profile is `host`), `reserve`/`static`, `vec[N, T]`, `manual`/`asm`
  validated. Output tab shows stdout, exit/steps/ticks/time, a stdin box
  (the OSL shell example reads commands from it) and the 160×120 software
  framebuffer when a program draws (`fb_set`/`fb_clear`, e.g. ball).
- **Exemplos**: every `examples/*.ovsb` from the repo plus
  `examples-extra/` (unique features, vec, fix physics), bundled at build.
- **Docs**: every `docs/*.md` + README, bundled at build, readable offline.

## Build

Manual pipeline, no Gradle (same recipe as the other OVSB Android apps):

```sh
./android/build.sh            # -> android/ovsb-l-studio.apk
./android/build.sh out.apk    # custom output path
```

Needs an Android SDK (`ANDROID_SDK`, default `~/dev/env/android-sdk`,
build-tools 36.0.0, platform android-36) and a JDK 21 (`JAVA_HOME`).
Signed with a local debug keystore generated on first build
(`android/.tools/`, git-ignored). minSdk 26, targetSdk 34,
package `dev.bugsappetit.ovsbl`.

## Limits

- Interpreter, not the AOT/QEMU path: no bare-metal, no C lowering on
  device. Step limit 20M guards infinite loops.
- `only os:` blocks are pruned in the app (profile `host`), same rule as
  the desktop toolchain.
