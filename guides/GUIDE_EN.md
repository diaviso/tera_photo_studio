# TeraPhoto Studio guide

Version 0.9.1. [Version française](GUIDE_FR.md).

TeraPhoto Studio sorts, edits and enlarges your photos on your computer. Your original files are never modified. Unless you ask for it, no photo leaves the computer.

Words between quotation marks “ ” are the ones you will read on screen.

## Contents

1. [Installing](#1-installing)
2. [First steps](#2-first-steps)
3. [Importing and sorting](#3-importing-and-sorting)
4. [Editing](#4-editing)
5. [Protecting people](#5-protecting-people)
6. [Enlarging, with or without AI](#6-enlarging-with-or-without-ai)
7. [Processing many photos](#7-processing-many-photos)
8. [Exporting and printing](#8-exporting-and-printing)
9. [AI models](#9-ai-models)
10. [External services and extensions](#10-external-services-and-extensions)
11. [Storage and backups](#11-storage-and-backups)
12. [Putting a backup back, and when something goes wrong](#12-putting-a-backup-back-and-when-something-goes-wrong)
13. [Settings and accessibility](#13-settings-and-accessibility)
14. [Keyboard](#14-keyboard)
15. [Uninstalling](#15-uninstalling)
16. [Known limitations](#16-known-limitations)

## 1. Installing

**What you need.** A computer running Windows 11, with an ordinary 64-bit processor (x64). The application has only been tried on a single computer: how it behaves elsewhere is not known.

1. Double-click the installation file.
2. Windows shows a warning: read the next paragraph before you go on.
3. Follow the steps. No administrator password is asked: the application is installed for your account only.

**The Windows warning.** The installer is not signed yet. A signature lets Windows check who made a program. Without one, Windows says “Unknown publisher” and may stop the file with a large blue window. This warning is justified: Windows cannot know where the file comes from, and this guide cannot prove it to you either.

- Go on only if you received the file directly from the person or organisation that distributes it. In the blue window, the “More info” link reveals the button that runs the file.
- If the file comes from anywhere else, or if you have a doubt, do not open it.
- Never turn off your antivirus to install the application. If it blocks the file, stop and ask for help.

**Internet.** The application relies on WebView2, a Microsoft component already present in Windows 11. If it is missing, the installer downloads it from Microsoft. Installing without Internet has not been tried.

**Changing version.** Run the new installer over the old version. Your catalogue, settings and edits stay. The application never looks for an update by itself, and the “Updates” page of the settings is closed in this version.

## 2. First steps

The first time it opens, four pages welcome you:

1. “Welcome”: language and appearance.
2. “What the application promises”.
3. “Your computer”: what the application found, and the folder for work images. Choose another drive if yours is small.
4. “Over to you”: import your first photos.

“Skip” closes this introduction. To see it again: “Help”, then “See the introduction again”.

**Finding your way.** On the left of the window:

| Screen | What it is for |
|---|---|
| “Library” | see, sort and find all your photos |
| “Studio” | work on one photo |
| “Automate” | apply a series of steps to several photos |
| “Jobs” | follow what is in progress |
| “Settings” | adapt the application |
| “Help” | read a short answer without leaving the application |

At the bottom left, the application says whether it is working. It also shows “Offline, on this PC” or, if you decided so, “External services allowed”.

**Looking for an action?** Press Ctrl+K, or click “What do you want to do?”. Type a few letters, then press Enter.

**A first try in five minutes**

1. Drag a photo into the window.
2. Double-click it: it opens in the Studio.
3. In the “Edit” tab, look at what the “Assistant” suggests, then click “Apply” if you like it.
4. Press P to compare with the photo as it was.
5. In the “Export” tab, choose a folder, then click “Export”. A new file is written. The original has not changed.

## 3. Importing and sorting

### Importing

Drag photos or a folder into the window. You can also use the “Import” button, or “Import a folder”.

- **Formats it reads**: JPEG, PNG, TIFF, WebP and the RAW files of many cameras.
- **iPhone photos (HEIC)**: Windows needs two extensions, see below.
- **Formats it refuses**: the RAW files of a few very recent cameras. The application tells you with a message.
- Your files stay in their folders. The application keeps their location and a thumbnail.
- A photo already present is not added twice.
- A file can be 1 GB at most.

**For iPhone photos**, install from the Microsoft Store:

1. “HEIF Image Extension”, free;
2. “HEVC Video Extensions”, about €1.

Then import your photos again. In Settings, the “HEIC (iPhone)” box says whether everything is there, or what is missing. Without these extensions, an iPhone can also produce JPEG files: iPhone Settings, Camera, Formats, “Most Compatible”.

The application then measures each photo and looks for people, on your computer. You can go on working meanwhile. If a file was refused, the reason is in “Jobs”, under “Worth noting”.

### Giving your opinion

Choose a photo, then press:

- 1 to 5 for stars, 0 to remove them;
- P for “Pick”, X for “Reject”, U for “No choice”.

The arrows move to the next photo. Ctrl+Z undoes the last change, until you close the application.

The right panel adds tags, a note, an album or a project. It also shows the caption written in the file: title, description, creator, rights, keywords. “Turn keywords into tags” makes them into tags. The caption itself cannot be edited here.

### Filing and finding

The “Organise” column, on the left, holds:

- ready-made views: “All photos”, “Last import”, “Picked”, “Rejected”, “To check”, “Enlarged”. Others appear when they are useful: “Without people”, “Not found”, “Removed”;
- “Scenes and duplicates”;
- your albums, your tags and the original folders.

Create an **album** with “New album”. Drag photos onto it. A photo can be in several albums without being copied. A **project** gathers the photos of one piece of work: those you import while it is open go into it.

**Searching.** Ctrl+F searches names, folders, tags, notes and cameras. “Filters” adds stars, your choices, the format and remarks: “Possibly blurry”, “Very dark”, “Very bright”. “Save as an album” keeps the search: that album then fills itself.

### Photos that look alike

Under “Scenes and duplicates”:

- “Look-alikes”: photos that are almost the same;
- “Bursts”: photos taken less than three seconds apart;
- “Exact copies”: the same file in several places;
- “Scenes”: photos taken one after another in the same light ([see series](#series-and-scenes)).

“Compare full size” shows two to four photos side by side. “Pick the sharpest” chooses for you, from the sharpness measurement. “Not duplicates” undoes a group.

These groups and remarks are suggestions, and sometimes wrong. A photo that is blurry or dark on purpose will be flagged by mistake. Nothing is rejected without you.

### Removing a photo

“Remove from the library” takes the photo off the screen. Its file stays on the disk. It waits in “Removed”, where you can put it back.

“Erase from the catalogue” goes further: your stars, notes, edits and enlargements of that photo are lost. The original file always stays.

### A file was moved

The photo goes to “Not found”. Click “Look for the originals” and point to the folder. The application compares the content, not the name: another photo cannot take its place.

## 4. Editing

Open a photo in the Studio, “Edit” tab. Each setting saves itself in the catalogue. Nothing is written to your file.

- Double-click a slider to reset it.
- Click its value to type it yourself.
- Above the photo, “Compare” adds a divider to drag. “Side by side” shows both images.
- Judge sharpness and noise at “Actual size” (key 1): on the reduced photo, their effect is hard to see.

### The assistant

It measures the photo and says what it saw: dark photo, coloured light, visible noise… It suggests a setting for each point. Nothing is applied without your click. “Remove” takes a suggestion away, “Apply all” takes them all. These are estimates: trust your eyes.

### Styles

Sixteen styles are supplied, each shown on your photo. Click one, then set its “Strength”.

Happy with your edit? “Keep my edit” turns it into a style. You can also save it as a file to give it away, or receive one with “Import”.

### The settings

| Group | What it does |
|---|---|
| “Light” | exposure, contrast, highlights, shadows, whites, blacks |
| “Colour” | temperature, tint, liveliness of colours. The “Pick a grey in the photo” picker corrects a photo that is too yellow or too blue |
| “Curves” | fine control of light and of each colour |
| “Colour mixer” | act on a single family of colours |
| “Shadow and highlight colours” | tint dark and light parts separately |
| “Black and white” | turn to black and white, and set the share of each colour |
| “Colour table” | apply a .cube file |
| “Sharpness and noise” | sharpness, noise, colour blotches, moiré, JPEG blocks, slight blur, fringes |
| “Effects” | local contrast, haze, darker edges, film grain |

“Reduce slight blur” does not save a photo that is shaken or out of focus.

### Cropping

The “Crop” tab cuts, straightens, turns and mirrors the photo. “Leaning lines” corrects a building that seems to fall. The application warns you if the edge of the frame cuts through a head. “Go back to the original frame” undoes all the cropping.

### Areas

The “Areas” tab edits part of the photo. Choose “Gradient”, “Oval”, “Brush”, “Similar colours” or “Sky”, then set the sliders of the area.

- “Show the area” colours it. Always check: the sky is found by calculation.
- “Act everywhere else” inverts the area.
- “Replace the area” makes it transparent or fills it with a colour. Transparency is kept in PNG, TIFF and WebP, not in JPEG.

This tab is closed as long as the whole photo is protected ([see protection](#5-protecting-people)).

### Repairing

The “Repair” tab hides dust, a wire or a scratch. Paint over the flaw: a nearby piece covers it. “Blend” merges the colours, “Copy” keeps them as they are.

The application finds the place to copy by itself. To choose it yourself, use “Choose what to copy”, or Alt+click. A protected person cannot be repaired.

### Variants

A variant is a second edit of the same photo, without copying the file. In “Variants”, click “New variant”: it starts from what you see, then goes its own way. Exports and batches use the open variant. Two variants cannot be compared side by side.

### History

“History” keeps every step. Click one to go back to it: the later ones are not erased. The pencil gives a name to an important step. “Go back to the original photo” removes the whole edit.

### Giving the same edit to other photos

“Copy the settings”, open another photo, then “Paste the settings”. You choose which groups to paste. Each group is pasted whole, and the copy is forgotten when you close the application.

## 5. Protecting people

The application looks for people and protects their heads: face, hair and a margin around them. This protection is on from the start for every photo. Hands and bodies are not part of it.

The “People” tab says what was found and shows the protected zones in colour. **Look at them.** Check children, hairstyles, veils, profiles and people seen from behind most carefully.

### Answering the application

| What you see | What you can do |
|---|---|
| A head was missed | “Add a head”, then circle it on the photo |
| Every head is covered | “These zones cover everyone” |
| There really is nobody | “There is nobody in this photo”: all protection is lifted |
| You made a mistake | “Go back to what the application found” |

**The whole photo stays protected** when the application has a doubt, when it found nobody, and as soon as two people are present. This lasts until you answer. Meanwhile, settings have tighter limits, AI is not used, and the “Areas” and “Repair” tabs may be closed.

To answer for several photos at once, open the “Without people” view in the library. Look through it carefully before you click “There is nobody in these photos”.

### The three modes

The mode is chosen photo by photo.

| Mode | What may change |
|---|---|
| “Strict” | on people, only light and colours, within limits. This is the starting mode, and the one we recommend |
| “Pro” | noise and sharpness may also touch people, slightly. The result is measured; if it drifts too far, the application asks for your decision |
| “Documentary” | framing, light and colours of the whole photo only. No area, no AI, no sending to a service |

Leaving “Strict” for a less protective mode asks for your agreement in a Windows box. When a decision is asked, compare with the photo at actual size, then choose “Accept this result” or “Refuse it”.

### What the application guarantees

- Protected zones follow the rules of the chosen mode. A style, a workflow, an AI model or an extension cannot get around them.
- Every result is checked before export. If it breaks the rules, it is refused.
- AI adds no detail to a protected person.
- Nobody is recognised. The application spots where a head is, never whose it is.

### What it does not guarantee

- **Finding everyone.** A head that was missed and not added is not protected.
- **A face unchanged to the pixel.** Light and colours may move, within limits. Enlarging computes new pixels everywhere. A JPEG file changes the whole image very slightly; PNG, TIFF and WebP avoid that last point.
- **Judging for you.** The limits were set by calculation, not on real faces.

## 6. Enlarging, with or without AI

Open the “Enlarge” tab and choose the size:

- “Multiply”: 2, 3, 4 or 8 times;
- “Long side”: 4K, 8K, 16K, or a number of pixels;
- “Frame”: a width and a height not to exceed.

The screen shows the final size, the print size at 300 dots per inch and the estimated time. Then click “Enlarge”.

4K, 8K and 16K are dimensions. A small photo taken to 8K has more pixels, but does not show what the camera did not see. A result cannot exceed 250 million pixels.

### Without AI

This is the starting method. The image becomes larger and no detail is made up. A soft photo stays soft.

### With AI

Turn on “Add detail with AI”. Everything happens on your computer, without Internet. “Detail strength” sets the effect.

- **This detail is estimated.** It was not in the photo and may be wrong. Compare at actual size before you keep the result.
- AI never touches protected people. If the application is not sure it found them all, it works without AI and says so. Confirm the zones in the “People” tab to allow it.
- On a heavily compressed JPEG, AI may accentuate the flaws.
- If processing fails, try “Without the graphics card”: it is slower, but sometimes safer.

The quality of this function was measured on computer-made images, and has not yet been judged on real photos.

### The result

It appears in “Results”, with the outcome of the check: “Check passed”, “Needs review” or “Result refused”. “What was done” details each operation. “Export this result” makes a file from it.

“Before the last edit” marks an outdated result: you changed the photo since. Enlarge it again.

## 7. Processing many photos

### Batches, from the library

Choose several photos: Ctrl+A takes them all, Shift and the arrows extend the choice. Tabs appear on the right.

- “Edit”: start from the assistant, a style or a model photo. Everything is undone in one go.
- “Enlarge”: the same size for all.
- “Export”: the same file choices for all.
- “Sheet”: see the [contact sheet](#the-contact-sheet).

Each photo keeps its own protection. Photos in “Documentary” mode do not receive the common edit.

### Workflows

A workflow is a series of steps: measure, correct, enlarge, check, write. The “Automate” screen offers eleven, for example “Upgrade to 4K”, “Old photo” or “Print ready”.

1. Choose your photos in the library.
2. In “Automate”, click a workflow. The application shows what each step will do, without starting anything.
3. Click “Try on three photos”: you see real results, with no file written to your folders.
4. Choose the destination folder.
5. Click “Run on n photos” (n is the number of photos you chose).

To build your own, click “Edit a copy”. Steps connect by themselves, and the screen says what is left to fix. A workflow can be given as a file, and imported.

### Series and scenes

In the library, “Scenes” gathers photos taken one after another, with the same camera and in the same light. The star marks the reference.

1. Edit the reference photo.
2. Go back to the scene and click “Match to reference”.
3. The other photos follow, each with its own light and colour correction.

“Separate” and “Merge with next” correct the groups. “Use as reference” changes the reference photo. A photo without a capture date goes into no scene.

### Following the jobs

The “Jobs” screen lets you pause, resume, move to the front or cancel. A paused batch first finishes the photo in progress.

Closing the application cancels nothing: jobs resume the next time you open it. A batch you had paused stays paused. “Show the report” summarises a finished batch and can be saved as a table. “Run again” takes up what failed.

## 8. Exporting and printing

Exporting always writes a **new** file. An existing file is never replaced. Choose the folder, then click “Export”.

### Choosing the format

| Format | What it is for |
|---|---|
| JPEG | sending, publishing, ordering prints. Light. Quality goes from 60 to 100 |
| PNG | keeping the image without loss. Opens everywhere, heavier |
| TIFF | a printer or another photo editor |
| WebP | the web, without loss, lighter than PNG |

For “Colours”, keep sRGB if you are not sure. Display P3, Adobe RGB and ProPhoto RGB are for specific uses. “Depth”: 16 bits for editing elsewhere, 8 bits otherwise.

### Choosing the size

- “Full”: the size of the edited photo.
- “Screen”: a long side in pixels. The photo is only reduced.
- “Print”: a width and a height in millimetres. 300 pixels per inch suits a print seen from close up.

If the photo does not have the same shape as the paper, choose: “Whole” (everything is visible, one side shorter), “Fill” (the edges that stick out are cut), or white or black margins.

The application does not print by itself. Give the file to your printer or to your printing software.

### Soft proof

In the Studio's “Export” tab, “Show the colours of the file” shows the colours that will remain. “Point out lost colours” paints them in magenta, on screen only.

“Add a profile” takes the ICC profile given by a print shop. It is used for the proof, not for the exported file. The proof is an estimate: only a test print can be trusted.

### Captions and information

| Choice | What the file contains |
|---|---|
| “Keep, without the GPS position” | shooting information and the caption, without the place. This is the starting choice |
| “Remove everything” | no shooting information, no caption, no stars |
| “Keep everything, GPS position included” | everything, including the exact place |

The caption is the title, description, creator, rights and keywords. Be careful: a person's name written in a caption or in the file name goes with the photo.

“Add a provenance report” adds a small file that says what was done. It informs but proves nothing: it is not signed.

### File names and watermark

“File names” puts together the photo's name, a number, the width or the height. This pattern is forgotten when you close the application.

“Watermark” places text or a logo on the copies. It is never placed on a protected person. If the people in a photo are not outlined, it can only go in a white or black margin.

### The contact sheet

Choose several photos in the library, then “Sheet”. You get A4 pages as JPEG, with 12, 20, 35 or 48 photos per page. “Write the file names” adds the names.

## 9. AI models

A model is a file that knows how to do one task. The application already contains some for two uses: adding detail when enlarging, and finding people to protect them. They are free and work without Internet.

In “Settings”, “AI models”:

- “Added by you”: “Import a file…” accepts an upscaling model in ONNX format, in a single file of 512 MB at most. It is checked, then tried in isolation, before it can be used. Check for yourself that you have the right to use it.
- “To download”: no download is open in this version.
- “Speed of this computer”: “Measure” gives the real time of each calculation on your machine.

## 10. External services and extensions

**Everything is closed from the start.** The application works entirely without external services. You can skip this chapter.

### Opening a service

In “Settings”, “External services”, the “Reach no external service” switch is on. Turning it off asks for your agreement in a Windows box.

Only one service is planned: fal.ai. It is shown as “Not qualified”, because **it has never been tried with a real key**. Its real prices, delays and results are not known to us. You need an account with that service, and every sending costs money.

1. Turn the switch off.
2. Set this month's budget, in dollars. It starts at zero. Also set a limit with the service: only it knows the bill.
3. “Give a key…” opens a Windows box. Windows keeps the key encrypted.
4. “Test the key” checks that it works.

In the Studio, the “Enlarge” tab then shows “Hand over to fal.ai”. “Estimate the cost”, then “Send…”. Windows asks for your agreement for **every** sending.

**What can leave**: a copy of a photo **without people**, one at a time, without date, place or name. **What never leaves**: a photo where someone is, or could be, and a photo in “Documentary” mode. The application sends nothing by itself, even when a calculation fails here.

The same page shows the sendings, the costs and every connection. If a sending is “Uncertain”, it is never repeated by itself, so that you do not pay twice: click “Look with the service”.

### Extensions

An extension is a .teraplug file. It brings styles, workflows or colour tables, never a program. “Open an extension…” shows its content, then “Install” adds it. Install only what comes from someone you trust: the author shown is the one the file states.

### Tool servers (MCP)

This function is for people who know the subject. A tool server can suggest settings from a text you write. It never receives a photo, and nothing is applied without you. The external services switch must be turned off first. The text you write goes to that server: put nothing private in it.

## 11. Storage and backups

### Disk space

Enlargements take a lot of space. They wait in the “Work images” until they are exported. In “Settings”, “Storage”:

- “Maximum space”: automatic, or a number of gigabytes;
- “Folder”: another drive, in NTFS format. Many USB sticks are refused;
- “Free up space”: erases what can be computed again.

### Your backups

The catalogue holds your stars, tags, albums, notes, edits and settings. It is copied the first time you open the application each day, on this PC.

**Your photos are not in the backup.** Copy their folders to another drive yourself.

A copy on the same computer does not protect you from a disk failure. From time to time, plug in an external drive and use “Back up to a folder” (“Settings”, “Backups”).

## 12. Putting a backup back, and when something goes wrong

### Putting a backup back

1. Open “Settings”, “Backups”.
2. Choose a copy in the list and click “Verify”. For an external drive, use “Verify another backup”.
3. The application says whether the copy is healthy and what it contains.
4. Click “Put this copy back…” and confirm in the Windows box. The application reopens.

What you did since that copy is replaced. The previous catalogue becomes a backup itself, “Replaced catalogue”: you can return to it. Your photo files are not touched. Jobs in progress are abandoned.

If the catalogue no longer opens at start-up, the application itself offers the last readable backup.

### Common problems

| What happens | What to do |
|---|---|
| A photo cannot be found | its file moved: “Not found”, then “Look for the originals” |
| “Original changed” | another program changed the file: import it again |
| A slider is locked or limited | the photo is protected: answer in the “People” tab |
| Enlarging is done without AI | the reason is shown; often, people need to be confirmed |
| A calculation fails or the screen flickers | “Settings”, “Storage”: turn on “Do not use the graphics card” |
| The disk is full | “Storage”, “Free up space”, or another folder |
| JPEG is refused because the image is too large | a JPEG has 65,535 pixels per side at most: choose PNG |
| A job failed | read the reason in “Jobs”, then “Run again” |

### Asking for help

In “Settings”, “Privacy”, “Prepare and read” writes a text that describes the state of the application. It contains no photo, no file name, no person's name and no key. Read it, save it, then give it to the person helping you. The application sends nothing.

## 13. Settings and accessibility

| Page | What you set there |
|---|---|
| “Display” | appearance, language, text size, animations, backdrop behind the photo, Simple or Expert mode |
| “Library” | how photos are shown, import of subfolders, analysis |
| “AI models” | [chapter 9](#9-ai-models) |
| “Storage” | space, folder, graphics card, memory |
| “Export” | the choices offered for each export |
| “Backups” | [chapter 11](#11-storage-and-backups) |
| “External services”, “Extensions” | [chapter 10](#10-external-services-and-extensions) |
| “Privacy” | what is promised, and asking for help |
| “Keyboard” | the list of shortcuts |
| “Updates” | closed in this version |
| “About” | version, formats, licences |

“Restore the original values” only affects the page shown and never touches your photos.

**Seeing and using it better**

- “Text size”: four sizes.
- “Appearance”: dark, light or like Windows.
- “Animations”: “Reduced” limits movement on screen.
- Everything can be done with the keyboard: Tab moves from one element to the next, arrows choose or push a slider, Esc closes.
- “Single-key shortcuts” can be turned off if you press letters by accident. Shortcuts with Ctrl, and F1, remain.

What is kept and what can leave is detailed in the [privacy policy](CONFIDENTIALITE.md#privacy-policy).

## 14. Keyboard

### Everywhere

| Keys | Action |
|---|---|
| Ctrl+K | find an action |
| Ctrl+F | search for a photo |
| Ctrl+O | import photos |
| Ctrl+Shift+O | import a folder |
| Ctrl+Z | undo: the edit in the Studio, otherwise the last sorting change |
| Ctrl+Y or Ctrl+Shift+Z | redo an edit |
| Ctrl+E | export |
| G | go to the library |
| E | open in the Studio |
| F1 | help |

### In the library

| Keys | Action |
|---|---|
| 1 to 5 | give stars |
| 0 | remove the stars |
| P, X, U | pick, reject, no choice |
| Arrows | move from photo to photo. Shift extends the choice, Ctrl moves without choosing |
| Space | add to the selection, or take out |
| Enter | open in the Studio |
| Ctrl+A | select all |
| Esc | clear the selection |
| Del | remove from the library |
| Shift+F10 | the photo's actions |

In “Compare full size”, keys 1 to 4 pick a photo and Esc goes back.

### In the Studio

| Keys | Action |
|---|---|
| 0 | whole image |
| 1 | actual size |
| + and - | zoom in, zoom out |
| P | see before, then after |
| B | grey picker |
| Page up, Page down | previous, next photo |
| Arrows | move the image, the frame, a handle or the divider |
| Del | remove the chosen repair, head or curve point |

## 15. Uninstalling

Go through the installed applications, in the Windows settings.

The uninstaller offers a box to delete the application's data. It is not ticked beforehand.

- **Not ticked**: your catalogue, backups and edits stay. A new installation finds them again.
- **Ticked**: the catalogue, its backups on this PC, the work images and the keys of external services are erased. This is final.

In both cases, your photos, your exported files and the backups made in another folder stay in place. If the box is not ticked, Windows also keeps the keys of external services: “Forget the key”, in the application, erases them.

## 16. Known limitations

The most useful ones to know:

- The installer is not signed, and the application has only been tried on one computer.
- HEIC photos from iPhones need two Windows extensions, one of them paid. HDR light, Portrait depth and the video of a Live Photo are not kept.
- Only the first page of a multi-page TIFF is read.
- The search for people may miss someone, or see someone where there is nobody.
- The detail added by AI is estimated. It has not yet been judged on real photos.
- There is no recolouring of a black and white photo, and no correction of lens distortion.
- Tags, picks and edits stay in the catalogue: other software does not see them. Your stars do travel with exported files, unless you choose to remove everything.
- The preview is shown in sRGB colours, even on a richer screen.
- The external service has never been tried with a real key.

The full list is in the [known limitations](../KNOWN_LIMITATIONS.md) (in French).
