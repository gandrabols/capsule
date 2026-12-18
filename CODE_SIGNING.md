# Code signing policy

**English** · [Русский](#политика-подписи)

Capsule's Windows releases (`Capsule-Setup.exe` and the `Capsule.exe` packed inside it) are built only by the
[Release workflow](.github/workflows/release.yml) of this public repository, from a tagged commit.

Signing is being set up with the open-source program of the [SignPath Foundation](https://signpath.org).
Until it is approved, releases are not signed, and each one comes with a `Capsule-Setup.exe.sha256` file to check the download.
Once approved, releases will be signed with:

> Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

## Team roles

| Role | Who |
|---|---|
| Author, reviewer, approver | [@gandrabols](https://github.com/gandrabols) |

Every change reaches `main` from this repository only; every signing request is approved by hand by the maintainer.
All members use multi-factor authentication on GitHub and SignPath.

## What gets signed

Only the files the release workflow builds from the source in this repository. Nothing from other projects is signed.

## Privacy

Capsule does not collect or send any personal data. It goes online only for the weather (Open-Meteo), translations you ask for
(Google Translate, MyMemory) and update checks (GitHub). See the Privacy section of the [README](README.md#-privacy).

---

## Политика подписи

Релизы Capsule для Windows (`Capsule-Setup.exe` и упакованный в него `Capsule.exe`) собирает только
[Release workflow](.github/workflows/release.yml) этого публичного репозитория, из коммита с тегом.

Подпись оформляется через open-source программу [SignPath Foundation](https://signpath.org). Пока заявка не одобрена,
релизы не подписаны, и к каждому прилагается `Capsule-Setup.exe.sha256` для проверки файла. После одобрения релизы будут подписаны:

> Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

Автор, ревьюер и подтверждающий подпись — [@gandrabols](https://github.com/gandrabols). Каждый запрос на подпись подтверждается вручную.
Подписываются только файлы, собранные из исходников этого репозитория. Capsule не собирает и не отправляет личные данные.
