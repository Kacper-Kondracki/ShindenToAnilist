# Development

## Wymagania

- Node.js 24 i pnpm 12. CI używa Node.js 24.22.3 i pnpm 12.23.0.
- Stabilny Rust z obsługą edycji 2024, kompilator C/C++ i `protoc` (`protobuf-compiler` na Ubuntu).
- `ffmpeg` do generowania ikon przy uruchamianiu Tauri i budowaniu paczek.
- Na Linuksie skrypty deweloperskie Electrona używają `/usr/bin/electron`. Tauri wymaga m.in. nagłówków GTK 3 i WebKitGTK 4.1. Listę pakietów dla Ubuntu znajdziesz w [workflow CI](.github/workflows/production-builds.yml).

```bash
pnpm install --frozen-lockfile
```

## Uruchamianie

Na Linuksie `pnpm dev` uruchamia Vite i Electrona. Electron ładuje moduł Rust przez Node-API.
`pnpm dev:optimized` buduje ten moduł w profilu `release`.

Na Linuksie i Windowsie `pnpm dev:tauri` uruchamia Tauri razem z Vite.

Do pracy w przeglądarce uruchom `pnpm dev:grpc` i w drugim terminalu `pnpm dev:frontend`.
Frontend otworzysz pod `http://127.0.0.1:4173`. Serwer gRPC działa pod `127.0.0.1:45187`.
Możesz go też sprawdzić zapytaniami z `bruno/`.

## Kod

- `frontend/` — interfejs w Svelte 5 oraz klienci API.
- `electron/` i `tauri/` — okno aplikacji, komunikacja z frontendem i integracja z systemem.
- `crates/shinden-to-anilist-core/` — import list, dopasowywanie, baza i eksport XML.
- `crates/shinden-to-anilist-grpc/` — wspólna usługa Rust i samodzielny serwer gRPC.
- `crates/shinden-to-anilist-node/` — moduł Node-API dla Electrona.
- `proto/` — definicje Protobuf. Po zmianie uruchom `pnpm --filter frontend proto:gen`.

Więcej o podziale kodu jest w [ARCHITECTURE.md](ARCHITECTURE.md).

## Testy i formatowanie

```bash
pnpm --filter frontend check
pnpm --filter frontend test:errors
cargo test -p shinden-to-anilist-core -p shinden-to-anilist-grpc
```

Jeśli zmieniasz moduł Electron, po `pnpm build:native` uruchom
`node frontend/tests/native-addon.test.mjs`.

`pnpm format` formatuje cały projekt. Tylko Rust sformatujesz przez `cargo +nightly fmt`.
Ustawienia w `rustfmt.toml` wymagają nightly. Na same pliki frontendu wystarczy `pnpm format:frontend`.

## Budowanie paczek

| System | Polecenie | Wynik |
| --- | --- | --- |
| Linux | `pnpm export:linux` | Oba AppImage Electrona w `dist/` i `dist/electron-builder/` |
| Linux | `pnpm export:linux:tauri` | Plik wykonywalny i AppImage w `dist/tauri-linux/` i `dist/tauri-appimage/` |
| Windows | `pnpm bundle:tauri:windows` | Plik `.exe` w `dist/tauri-windows/` |

Do AppImage z systemowym Electronem potrzebny jest `appimagetool` w `PATH` lub pod ścieżką
wskazaną w `APPIMAGETOOL`. Na Linuksie możesz też zbudować `.exe` przez
`pnpm bundle:tauri:windows:xwin`, jeśli masz skonfigurowane `cargo xwin`.
