# The launch video and the Mac pictures

A shot list for the owner. The video is 60 to 90 seconds, recorded on a Mac, in Pine. The
pictures replace the Linux placeholders in the README and on the website.

## Rules for every shot

- **Only charted's own sample, or a file you made yourself.** No Microsoft samples, no
  client data, no Power BI window or logo.
- Say "opens" and "imports", and show the import report when a Power BI file is opened.
  Never call charted a version of Power BI, and don't say a report looks the same.
- If a take is sped up, say so on screen ("sped up").
- What is on screen must be in the release people can download on the day it is posted.

## Before recording

1. Use the release build from the `.dmg`, not `bin/dev`.
2. Start charted with its own state and documents folders, so your recent files don't
   show ([first-five-minutes.md](first-five-minutes.md), "Before you start", has the command).
3. System Settings: light mode, notifications off (Focus), the Dock hidden, a plain
   desktop. The menu bar stays: it shows this is a Mac.
4. charted: *Match system* (Pine), window 1440 by 900 points on a Retina display.
5. Make the Power BI file. Open the sample in charted and choose *Export Power BI project*.
   Open that in Power BI Desktop, check that it looks right, and save it as
   `Harbor sales.pbix`. This is also the first real test of an export: write down what
   goes wrong. **If it doesn't open, or you have no Windows computer to hand,** import the
   exported `.pbip` in shot 3 instead, and use the second line of its script.
6. Agent: installed and signed in beforehand. Never record a sign-in, an email address or
   an account page. Do one full practice run of the request in shot 6.
7. Record the screen with the system recorder (Shift, ⌘ and 5), the voice separately.

## The script, about 80 seconds

| Shot | Time | On screen | Voice |
|---|---|---|---|
| 1 | 0:00 to 0:08 | The Mac desktop. charted opens from the Dock on the *Sales overview* page of the sample. | "This is a sales report, with its measures written in DAX. And this is a Mac." |
| 2 | 0:08 to 0:18 | Pick another year in the slicer; the cards and lines move. Click *Camping* in the bars; the rest filters. | "charted is a free, open-source report editor. Everything runs on this computer." |
| 3 | 0:18 to 0:32 | *Open a Power BI project*, choose `Harbor sales.pbix`. The pages draw, the import report opens. Rest on the report for three seconds. | "It opens Power BI files, with the data inside, and lists what didn't come across." Without a `.pbix`: "It opens Power BI projects, and lists what didn't come across." |
| 4 | 0:32 to 0:46 | *New measure*. Type `Sales Growth % 2 = DIVIDE ( [Total Sales] - [Sales Last Year], [Sales Last Year] )` with the completions showing. Drop it in a table. | "Measures are DAX. On our test model, all but three of 3,550 queries gave the same answer as the Power BI Service." |
| 5 | 0:46 to 0:52 | *Themes*: point at Harbor, then Evergreen, and back to Pine. | "Make it look the way you like." |
| 6 | 0:52 to 1:08 | The Agent pane. Type "Add a page with sales by month and a region slicer". The page builds itself, marked "sped up". One Undo takes it back, one Redo returns it. | "Or ask the AI agent you already use. It works through charted's own tools, and one Undo takes it all back." |
| 7 | 1:08 to 1:16 | *Export Power BI project*. Finder shows the folder of text files. | "Your work goes back out as a Power BI project, in plain text files." |
| 8 | 1:16 to 1:22 | A still: the charted mark, the site's address, and the notice below in readable type. | "charted. Free, for Mac, Windows and Linux. Tell us what doesn't open." |

The notice on the last still, word for word:

> charted works with Power BI project files. It is not affiliated with or endorsed by Microsoft. Power BI is a trademark of Microsoft.

**Check the number in shot 4 on the day.** It is 3,547 of 3,550, from
`conformance/expected.json`, with Power BI's answers as of 3 November 2026. If more answers
have been recorded since, `node site/build.mjs` prints the new count.

**A 60 second cut:** leave out shots 5 and 7.

Give the video captions (most people watch without sound), and a text version of the
script beside it. No music is needed; if you add some, use a track you have the rights to.

## Pictures to take on the Mac

Whole window with its title bar, no shadow (hold Option as you click in the system's
window capture), 1440 by 900 points on a Retina display, so 2880 pixels wide. The height
grows by the title bar: update `width` and `height` in the page to match.

| # | Picture | Replaces | Used in |
|---|---|---|---|
| 1 | The sample's *Sales overview*, light (Pine), Fields pane open | `site/public/img/report-light.webp` | README, home page |
| 2 | The same, dark (Evergreen) | `site/public/img/report-dark.webp` | README, home page |
| 3 | The import report with one or two lines in it, over an opened report. charted's own sample with a visual changed; `ui/demo/site.shots.ts` shows how. | `site/public/img/import-light.webp` | Coming from Power BI |
| 4 | The Agent pane beside a page it has just built. No account name, no cost, no model name. | Nothing yet | AI agents page, if you want one |
| 5 | The first-start message and *Open Anyway* in System Settings, from the real download | Nothing yet | Install page, and to check its wording against what macOS really says |

Then: remove "Placeholder picture, taken on Linux" from the two captions in `site/pages/`
and "Taken on Linux" from the README, and run `node site/build.mjs`. The older pictures in
`docs/screenshots/` and the recordings in `docs/media/` show the previous look; no page
uses them now.
