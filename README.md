# Unisshi
A personal diary and logging cli app.
Specially if you need to check a few things off of your mind before ending
the day, and log internal thoughts in easy-to-map formats.

## Usage
- `unisshi today`: asks you for information about your day.
- `unisshi thought`: asks you for your current thought and adds it to
   your day report.
- `unisshi recheck`: asks you the checks you missed.

Use `--rewind <days>` with any of the three commands to select a different day's
report. The default is `0` (today); `1` means yesterday, `2` means two days ago,
and `-1` means tomorrow (with a warning).

- `unisshi --rewind 1 today`: create yesterday's report.
- `unisshi today --rewind 1 --overwrite`: back up yesterday's existing report
  before replacing it. Backups use `.md~`, `.md.1~`, and so on.
- `unisshi thought --rewind 1`: add a thought to yesterday's report. The thought
  keeps the time of entry.
- `unisshi recheck --rewind 1`: revisit yesterday's missed checks.

## Configuration
- All your diaries would be placed in `~/diary/`. Optionally, you can
  create `~/diary/template.json` with contents `{}` to start.
- To add checks, create an array in `template.json` called `checks` with each
  item being a Check item, a Check containing three
  fields: `item` (String), `expected` (bool), and `prompt` (String).
  Use a unique `item` for each check. Avoid newlines and surrounding whitespace.
  `today` and `recheck` warn if two items match after trimming whitespace.
  Both commands continue, and `recheck` uses the first matching check.
  Renaming an item may prevent `recheck` from finding it in an existing diary.
- To add queries, create an array in `template.json` called `queries` with
  each item being a Query item, each Query containing two fields:
  `item` (String), `prompt` (String).
- Unknown or duplicate fields in the template, checks or queries are errors.
  If the template cannot be read or parsed, `today` and `recheck` stop before
  changing the report. You can still run `today` without a template file.


## Report
This is especially an odd one relative to other normal diaries, but getting
used to it is not a troublesome matter.
**Example**:
```
## Checks
All checks covered.

## Queries
Mood: happy unengaged.

## Thoughts
[09:45]: I'm feeling dizzy!
[09:50]: Do I need to get more coffee?
```
There are basically three sections
(or fewer, depending on your `template.json` configuration):
- `Checks`: A list of everything unfinished, or `All checks covered` if you
  finished all your checks. An unfinished check starts with `[ ]` and, once
  marked done with `recheck`, disappears.
- `Queries`: A list of all queries, and their answers, separated by a colon.
- `Thoughts`: A list of all your thoughts, appended in order of being written,
  with the first part being the hour they're written in, and the second part
  being the thought itself. Although you might think your thoughts would be
  reference link definitions, no, they wouldn't. The inspiration for this format
  stems from how loggers in a lot of software work.
