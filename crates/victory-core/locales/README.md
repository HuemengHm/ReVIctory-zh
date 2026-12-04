# Interface translations

The launcher, overlay and profile dialogs use the same catalogs. English source
text is the message ID. Each locale directory contains UTF-8 TOML files grouped
by the part of the interface that owns the message. Cargo embeds them in the
executable.

* Put labels and help text under `[text]` and call `tr("Open")` when drawing.
* When one English word has different meanings, use a context. For example,
  `tr_in("weather", "Clear")` looks in `[context.weather]`. A missing entry
  displays the original text.
* Put messages with arguments under `[format]`. Use the same English string
  literal in `ui_format!` and pass each argument explicitly, e.g.
  `ui_format!("Profile \"{name}\" already exists.", name = name)`. Rust checks
  the format strings for each language. Use literal Unicode characters in
  message IDs. Named or numbered placeholders let translations reorder values.
* Translate labels at the point of display. Preserve profile names, paths,
  control IDs, environment variables, command arguments and saved option values.
* For feedback that stays on screen after an event, store an `i18n::Message`
  or use `message_format!`. Capture the event's values once before formatting
  so a language switch can redisplay the result without repeating the action.

To add another language, add its BCP 47 directory alongside `zh-CN`, register
its tag and native name in `i18n::Language`, and set the Windows dialog language
and launcher font for that choice. Both language selectors use `Language::ALL`.
