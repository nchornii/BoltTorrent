# Translating BoltTorrent

One file here is one language: `hu.po` is Hungarian, `pt-BR.po` is Brazilian Portuguese. The same file serves the
window, the notifications, the Web UI and the installer. You need no programming tools, and nothing in the code
has to change for a new language.

<!-- the table is written by `cargo run -p bolttorrent-words` -->
| Language | File | Translated |
| --- | --- | --- |
| English | in the code | 100 % |
| Русский | in the code | 100 % |
| Magyar | [hu.po](hu.po) | 100 % |
| Português (Brasil) | [pt-BR.po](pt-BR.po) | 100 % |
| 简体中文 | [zh-Hans.po](zh-Hans.po) | 100 % |
<!-- /the table -->

A text without a translation is shown in English, so an unfinished file is fine too. From 80 % on, BoltTorrent
picks the language by itself where the system speaks it; before that it can be chosen in the settings.

## A new language

1. Take [`bolttorrent.pot`](bolttorrent.pot), the list of all texts, and make a translation of it.
   In [Poedit](https://poedit.net) (free): **File → New from POT/PO File…**, choose the language, translate, save.
   A text editor works as well: copy the file, name it by the code of the language (`hu.po`, `pt-BR.po`,
   `zh-Hans.po`), and fill the empty `msgstr ""` lines. With Rust installed, `cargo run -p bolttorrent-words -- new hu`
   makes the file with its header filled in.
2. The header needs two lines: `Language: hu` with the code of the file's name, and `Plural-Forms`
   (Poedit writes both; [a list of them](https://docs.translatehouse.org/projects/localization-guide/en/latest/l10n/pluralforms.html)).
3. The first text to translate is the name of your language in your language: “Magyar”, “Deutsch”. The settings show it.

## Try it in BoltTorrent

Put the file into the folder of your own translations:

* Windows: `%APPDATA%\bolttorrent\languages\hu.po`
* macOS: `~/Library/Application Support/BoltTorrent/languages/hu.po`

(**Settings → General → Language → Open the folder** opens it.) Then choose the language in **Settings → General →
Language**. Save the file again and go back to the window: it says the new words at once. If the file has a mistake
in it, BoltTorrent tells the line.

## Send it

Open a pull request with your file in this folder: on GitHub, **Add file → Upload files** is enough. The check on the
pull request reads the file and says in words what is wrong with it, for instance a lost `{n}`. A translation comes
out with the next version, and your commits keep your name.

To correct a translation, change its lines and send it the same way. If you only noticed a wrong word, an
[issue](https://github.com/Piwqust/BoltTorrent/issues/new?template=translation.yml) is fine.

## What to look out for

* **`{n}`, `{name}`, `{size}` are values.** Keep them as they are, in any order: `{done} of {total} files` may
  become `{total} fájlból {done}`. A line “It may also use: {n}” names values the English text does without.
* **Spaces at the beginning and the end** belong to the text: it is joined to another one there. Keep them. Only Chinese
  and Japanese may leave one out beside their own signs.
* **Numbers, dates and units** are texts too. Translate `1.5` as your language writes one and a half (`1,5`), `1,000`
  as it writes a thousand, `50%` as it writes fifty percent, and every number in the window follows. `1, 2`, `1. 2` and
  `1: 2` tell the same way how it writes a comma, a full stop and a colon between two things.
* **Plurals** have a line for each form: `msgstr[0]`, `msgstr[1]` and so on, as many as the header promises.
* **One English word, two meanings:** `Open` is a button in one place and a state in another. Such texts stand in the file
  once for each meaning, and the `msgctxt` line says which one it is.
* **The Russian text** above each entry is what the authors wrote beside the English one. It often tells more
  about what is meant, and it shows how long the text may be.
* **Length:** most places give a text about a third more room than the English one takes. Buttons, tabs and column
  heads are the tightest.
* **Names stay:** BoltTorrent, qBittorrent, DHT, uTP, RSS, Python. “Air” is the name of the tab that seeds through a VPN;
  translate it if your language has a good word (Russian says «Эфир»), but then the same one everywhere.
* `#, fuzzy` marks a text whose English changed after it was translated. BoltTorrent shows English there until you look
  at it and take the mark off.

## For those who change the program's texts

Nobody writes `bolttorrent.pot` by hand. `cargo run -p bolttorrent-words` gathers the texts from the sources and brings
every translation up to date: new texts are added empty, changed ones become fuzzy, the ones that are gone move to the
end of the file. `cargo run -p bolttorrent-words -- check` tells what is wrong with the files.

A new text is a pair of literals side by side, `L("English", "Русский")`, or `Lf!("{n} of {total}", "{n} из {total}")`
when it has values in it. A comment `// translators: …` right above it is shown to the translators. When the same English
words mean two things, add a line to `crates/bolttorrent_lang/src/meanings.rs`.
