---
issue: 337
title: "[N18] Connect Guide on Windows"
state: done
opened: 2026-12-22
closed: 2026-12-27
github: https://github.com/Anant/tekt.orbiter/issues/337
owner: github
arkitype: [03, 04]
prerequisites: []
---

# Connect Guide on Windows

GitHub issue 337 is the request. `run_guide_turn` (#226) and the pointer overlay (#236) were built
and called only by tests. This connects them to the Guide Preview panel.

## What

1. The user asks a question in the Guide panel. `guide_look` finds the front app window that is not
   Orbiter's and returns its name, the recipient and what would be sent. No picture is taken yet.
2. On approval `guide_start` checks all of that again, takes one picture, makes one model call and
   returns the answer. The pointer goes to the first step.
3. The user steps through with `guide_show`. The pointer comes down on Stop, on Esc twice, when the
   window moves, closes or is no longer in front, and after two minutes.

Guide mode in Settings had a switch that nothing read. It is now the consent for this capability:
without it nothing is looked at. Microphone consent is another permission, so a typed question works
with voice off, and refusing the microphone leaves a Guide turn and its pointer alone.

Settings also has a list of apps Guide never looks at. It adds to the built-in list, and is checked
before the approval, before the picture and after the picture. An app added during the capture
counts, and the picture is thrown away.

## Why it cannot act

- `run_guide_turn` refuses every acting verb a model returns, whatever the planner said about it.
- The overlay trait can show and hide. It has no method that clicks or types, and its window lets
  clicks through.
- `no_guide_code_can_reach_anything_that_acts` fails if the code behind the Guide commands names an
  input, focus or launch API.
- An acting line is reported to the user as refused. It is not turned into a Drive request.

## What this rules out

- **Taking the window, the app or a position from the webview.** It supplies the words of the question
  and later the number of a step.
- **A picture of the whole display.** It would show windows nobody was asked about.
- **One approval for several pictures.** What is on screen changes between questions.
- **Following a window that moves.** The positions belong to one picture. Pointing at the wrong
  button is worse than not pointing.
- **Letting Guide hand over to Drive.** The user has to choose Drive.
- **Keeping the voice session open while the pointer is up.** Push-to-talk would be refused for up to
  two minutes. The pointer has its own stop, and every Stop reaches both.
- **Falling back to text when the model cannot take a picture.** Guide says so and stops.
- **Putting Guide back under microphone consent.** Principle 8 asks for one switch per capability.
- **A list of excluded apps that quietly shrinks.** An entry that names no app is refused, a window
  that has not seen the list cannot empty it, and a list that cannot be read turns Guide off.
- **Waiting out a capture after Stop.** The wait for a frame watches the stop and closes the session.
- **Calling it Beta.** #318 decided on "Preview". The Settings switch said Beta and now does not.

## Still open

- **It has not been run on a real Windows desktop.** The Windows code is type-checked and the choices
  it makes are tested on Linux. Try: ask about Notepad, step through, move the window, Esc twice from
  inside Notepad, and a display at 150 %.
- The picture must be exactly the size Windows reports for the window, or Guide refuses. Whether that
  holds for every maximized or oddly framed app is the first thing to learn from a real run.
- A provider may shrink a large picture before the model sees it, which would shift the pointer.
- A window that fills a 4K display can exceed the 8 MB limit on a picture. Guide then refuses.
- An always-on-top window is passed over, because the taskbar and overlays look the same. The
  approval names the window that was found instead.
- An excluded app is matched by its program name. "Word" does not match `WINWORD.EXE`; Settings says
  to use the name Guide shows when it asks.
- Drive does not read the user's list. It has the built-in one only (#338).
- With voice off there is no button for Guide. The way in is a Find with no results, Do it in Chrome,
  then the Guide tab.
- macOS and Linux have no pointer overlay. Guide says it is Windows only before anything else.
