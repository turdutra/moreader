# Messages of the web client and the Android app

All text a person reads is written here, once, in English (`en.json`) and Brazilian Portuguese
(`pt-BR.json`). Both clients are built from these files:

- `just i18n` writes `web/src/lib/i18n/messages.ts` (the keys), `messages/<language>.ts` beside it (the texts: a browser
  loads those of its own language only) and the `strings.xml` of the Android modules
  (`values/` and `values-pt-rBR/`). They are committed. Never edit them by hand.
- `just i18n-check` (part of `just lint`) fails when they are stale, when the two languages do not
  agree, or when the web client or the Android app has text outside the catalog. The Android CI job
  runs the Android half; the web tests (`web/src/lib/i18n/hardcoded.test.ts`) run both.

## Merging a branch that has text of its own

Run `just i18n-check` **before** `just i18n` (a string the branch reworded in a `strings.xml` is
reported as "differs from the catalog", and `just i18n` would write the old text over it). It names every web literal (`file:line`), every Kotlin literal on screen and
every string somebody added to a `strings.xml` by hand. For each one add the message to both JSON
files (an Android resource `name` becomes `android.<module>.<name>`, `%1$s` becomes `{name}`), use
it from the code, then `just i18n`. `just i18n` does not overwrite a `strings.xml` that still has
strings the catalog lacks. To drop a message on purpose, remove it from the JSON files and run
`node scripts/i18n.mjs --prune`.

## Keys

Nested objects; a key is its path (`web.library.noMatches`).

| Prefix | Used by |
|--------|---------|
| `common.*` | both clients: shared words and phrases, `common.serverError.<code>` for the server's error codes |
| `genre.<slug>` | the genres (ADR 0026); Android through aliases |
| `reader.*` | the web reader (and Android, through aliases) |
| `web.*` | the web client |
| `android.app.*`, `android.reader.*`, `android.comic.*` | that Android module; the last part is the resource name |

A value that starts with `@` is an **alias**: `"cancel": "@common.cancel"` is the same message as
`common.cancel`. Use it so that a shared phrase is written only once. An alias is the same in both
files.

## Syntax

- `{name}`: a value. Both languages use the same names; their order may differ. Android gets
  `%1$s`, `%2$s` in the order in which the **English** message has them, so the Kotlin code passes
  the arguments in that order.
- `{name:d}`: a value the Android code passes as a number. It is required there: without it the
  resource says `%s` and Android lint fails the build. `{name:02d}` or `{name:.1f}` also set a printf
  format. Both languages declare the same. Only for `android.*` messages: the web client does not
  read these formats.
- `{count, plural, one {# book} other {# books}}`: exactly the forms `one` and `other`, at most one
  plural in a message; `#` is the number. On the web `one` is used for exactly 1. Android follows
  its own rules (in Portuguese 0 also takes `one`); the generator repeats `other` as the `many`
  form that Portuguese Android resources must have.
- Everything else is plain text: apostrophes, quotes, `%`, `&`, `<` and new lines need no escaping.

## Using a message

- Web: `import { t } from '…/i18n/index.svelte'`, then `t('common.cancel')` or
  `t('common.books', { count })`. The keys and their arguments are typed. Call `t()` where the text
  is shown (template, `$derived`, function), not in a module constant, so that a change of language
  shows at once; in tables keep the key (`MessageKey`) and call `t()` on it.
- Android: `stringResource(R.string.…)` / `pluralStringResource(R.plurals.…)`.
- Server messages stay English. The clients word the codes of `common.serverError.*` (on Android
  also list the code in `data/api/ServerErrors.kt`) and show the server's text for the rest.

A line that must have a literal (a name of another program's menu) gets `i18n-ignore` in a comment.

## The language in use

- Web: the choice in Settings (kept in this browser), else the browser's languages (`pt*` gives
  Portuguese), else English.
- Android: the phone's language, or the choice on the Languages screen (on Android 13+ it is also
  in the phone's settings for the app).

## Glossary (pt-BR)

Use *você* (never *tu*), sentence case, short labels.

| English | Português |
|---------|-----------|
| book / ebook / audiobook | livro / e-book / audiolivro |
| comic / manga | quadrinho / mangá |
| library | biblioteca |
| download (verb and action) | baixar (the noun "download" is fine) |
| sign in, log in / sign out, log out | entrar / sair |
| settings | configurações |
| scan (of a library) | varredura |
| folder / reading list / smart folder | pasta / lista de leitura / pasta inteligente |
| highlight / bookmark / note | destaque / marcador / nota |
| review / rating | resenha / avaliação |
| series / volume / chapter | série / volume / capítulo |
| hide / unhide | ocultar / reexibir |
| app password | senha de aplicativo |
| device | aparelho |
| voice model | modelo de voz |
| follow the voice | acompanhar a voz |
| e-reader | leitor de e-books |
| save / delete / remove | salvar / excluir / remover |
| needs review | precisa de revisão |
