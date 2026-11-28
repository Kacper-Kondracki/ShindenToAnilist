# Contributing

Instrukcje uruchamiania, testowania i budowania są w [DEVELOPMENT.md](DEVELOPMENT.md).

## Zgłaszanie błędów

Podaj wersję aplikacji, system, źródło listy i kroki, po których pojawia się błąd.
Jeśli masz komunikat błędu albo fragment logu, dołącz go do zgłoszenia. Ścieżki logów są
w [README](README.md#logi-diagnostyczne).

## Pull requesty

- Opisz, co zmieniasz i jak to sprawdziłeś.
- Uruchom testy i formatter dla zmienionych plików.
- Przy zmianie `proto/` dołącz wygenerowane pliki TypeScript.
- W nazwie commita użyj krótkiego opisu, np. `fix(import): restore AnimeZone list imports`.

## Wydania

1. Ustaw wersję przez `pnpm version:bump 1.2.0` i sprawdź ją przez `pnpm version:check`.
   Skrypt aktualizuje manifesty i `Cargo.lock`. Tauri czyta wersję z głównego `package.json`.
2. Dopisz opis w [CHANGELOG.md](CHANGELOG.md) i zatwierdź zmiany.
3. Wypchnij tag w formacie `vMAJOR.MINOR.PATCH`, np. `v1.2.0`. Utwórz GitHub Release dla tego
   tagu pod tytułem **ShindenToAnilist** i wklej wpis z changeloga.
4. Sprawdź, czy **Production Builds** dołączył paczki z Windowsa i Linuksa do wydania. Jeśli
   build skończył się przed utworzeniem wydania, uruchom **Attach Release Assets** z tagiem i ID
   udanego buildu dla tego samego commita.
5. Po dodaniu paczek podmień linki do pobrania w README.
