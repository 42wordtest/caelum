# Automations: from first schedule to failed run

**Start with the result.** The app already knows why a run failed, whether there is a checkout to inspect and which permission a template requests. In a compact window it gives more space to marking an item read than to answering those questions.

## Evidence and priorities

Native desktop at [v0.1.311](https://github.com/caelurium/caelum/tree/27d30a61), built from `27d30a61`. I captured the ten automation previews and replayed 38 states in light and dark at 800 × 620 and 1280 × 1000. These are crops of the 2× Rune captures at one pixel per logical point. The sidebar takes 312 pt and the titlebar 48 pt. Coordinates below are window-relative. The original frames, scripts and element trees are separate from the plates.

Scores are design judgments, 1 (low) to 5 (high). Frequency is an estimate, not usage data. Confidence concerns the observed problem; the proposed improvements are hypotheses.

| Task | Frequency | Severity | Comprehension cost | Effort | Inconsistency | Confidence | Potential | Priority |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Understand a failure and open the right evidence | 5 | 5 | 5 | 4 | 4 | 5 | 5 | P0 |
| Review permissions and save a schedule | 4 | 5 | 4 | 5 | 4 | 5 | 5 | P0 |
| Keep a filtered Inbox while investigating | 4 | 3 | 4 | 4 | 5 | 5 | 4 | P1 |
| Check a definition before running it | 4 | 3 | 4 | 3 | 3 | 4 | 4 | P1 |
| Start a first automation | 2 | 3 | 4 | 3 | 3 | 4 | 5 | P1 |

## Inbox and recovery

![Inbox, missing VM evidence after scrolling, reselecting a filtered Inbox and wide rows](previews/automations-triage.png)

**01, 05 · Read a failure.** The first result starts at y=209, after three rows of controls. Five of six rows fit completely. The failed VM result gets 296 of the available 448 pt; its siblings get different widths because Mark read, Mark unread and Cancel vary. The reason for *Fix failing CI* cuts off before “locked by another checkout”. This run has no checkout to open. Hover reveals the reason but covers other rows. Keep the written statuses and direct route to a retained session. Test a fixed action area against a result-first row with inline disclosure. Success: read the full cause by keyboard without launching a session, and reach the retained checkout in one press.

**02 · Missing evidence.** Pressing *Nightly VM audit* with no saved files leaves the user in the correct workspace. But the alert starts at y=658, below the 620 pt window. Here it is after scrolling 90 pt; New automation has scrolled away. Keep the safeguard against opening an unrelated session. Test a visible error next to the list controls. Success: see the failure without scrolling and recover without losing the filter.

**03–04 · Keep scope.** Select Failed, then press the already-selected Inbox. Three matching runs become six. Visiting Manage and returning also clears the filter. The distinction between definition, project and result filters is useful. Test a stable switcher with explicit filter changes. Success: both routes retain the same three IDs; filtering to an empty result has an obvious way back. The active run is third in this fixture; the live [snapshot](../../crates/caelum-core/src/automations/service.rs) already sorts active runs first. Do not infer a production sorting fault from that difference.

## Create and edit

![Initial and scrolled schedule, Boat connection barrier and wide cron field](previews/automations-editing.png)

**06–07, 10 · Verify a weekday schedule.** Before scrolling, the cron expression is visible but Provider starts at y=633, Permission at 819 and Create at 903. The form spends three lines explaining UTC scheduling without translating `0 9 * * 1-5`. Wide fields jump between 280, 928 and 232 pt. The prompt and direct cron editing are strengths. Compare a short aligned form with a separate settings column. Success: at 800 pt see the prompt, schedule meaning, target, permission and save action together for this example. A longer prompt must remain editable.

**08–09 · Resolve a blocked save.** The VM choice is visible, but Check Boat connection starts at y=704 and its explanation at 840. The availability check correctly distinguishes remote from local providers. Keep it and bring the reason and remedy together. Cancel after editing the first definition returned focus to `nav-provider` in the sidebar; it should return to the originating control.

## First use and management

![Empty Inbox and template menu, Manage and its actions, two empty filtered lists](previews/automations-setup.png)

**11–12, 15–16 · Start or resume.** Before the first automation, after filtering to Queued and after restoring the last archived failure, the page says “No results”. Only one of those situations calls for a template. Six usable templates are behind New automation → Template. Try showing real starters on first use with the trigger and write permission visible before selection. Success: open a populated, unsaved draft in one press; a filtered Inbox must never masquerade as first use.

**13–14 · Check before running.** Manage groups by project, keeps Run directly available and shows the next scheduled time. A paused job and an event listener are distinguishable. Nothing says whether the job is already running or last failed until the user opens **… → Run history**. Try aligning the trigger and execution details with a direct route through the latest activity. Success: identify running, failed and paused definitions and open just their history without going through a menu.

These replays exercise offline fixtures. They cannot establish how often people miss a failure or how quickly they learn a new layout. The connection, checkout and VM actions are not live provider runs.

## Comparing two layouts

I built both layouts in the desktop app. Each pair uses the same project, data, task, theme, window and crop. In 17–18 I filtered to Failed to remove differences in active-run ordering. In 21–22 I chose the same event template so that schedule controls would not affect the comparison. The dimensions below come from the native element trees; the preferences are design judgments.

![The same three failures arranged by status or by name, and the same six starters as one list or two groups](previews/automations-study-reading.png)

**17–18 · Which run failed and why?** A lines up the outcomes on the left. That makes status easy to compare, but in this filter it repeats “Failed” three times before you get to a name. The project disappears and the action strip narrows the explanation. B starts with the name, keeps the project and puts actions above the explanation. Both cut off the checkout lock. I kept B's reading order, aligned the status and action columns, and allowed two lines for failures. A successful result still gets one line.

**19–20 · Find a starter that can change files.** The flat list ends at y=531. Grouping by trigger costs 43 pt, but the sixth option still fits at y=574. I chose the groups: they put the three scheduled tasks together for comparison and keep the permission visible in both groups. Whether this helps people find a specific template faster is unmeasured.

![Side-by-side and single-column editors for Fix failing CI, then two ways to edit the same weekday schedule](previews/automations-study-form.png)

**21–22 · Review the prompt and write permission.** A puts execution settings beside the prompt, so the last field ends 144 pt higher. But the columns stretch separately: the gap from the bottom of Name to the top of Prompt is 108 pt, versus 38 pt in B. I chose B's 720 pt form with 232 pt execution controls. It keeps the same order when the window narrows and leaves room for a longer prompt.

**23–24 · Change the time, keep the days.** A translates the expression but still requires editing minute before hour. B makes the time directly editable in the same space. I chose B, with **Custom cron** for more complex schedules. Opening a saved expression only selects a preset if converting it back would produce the exact same string.

## Results in the running app

![Inbox before and after, reselecting Failed, expanded checkout error and missing VM evidence](previews/automations-results.png)

**25–26 · Scan the Inbox.** The first result's name now starts at y=153. All six rows fit, ending at y=573. The same runs appear in both captures; the revised fixture mirrors the live service's active-first order. The checkout-lock reason is readable without hovering. Opening the linked name goes directly to the retained work; expanding the summary leaves the read state alone.

**27–30 · Investigate and return.** Selecting Failed and then Inbox kept the same three run IDs, as did a trip through Manage. Expanding the last run scrolled its checkout and session into view while the filter stayed at y=100. Escape collapsed the details and Return reopened them. A missing VM transcript now produces a dismissible message at y=145 instead of y=658. Dismissing it while filtered kept the three failures.

![Weekday editor and blocked VM setup before and after, switching to custom cron and recovering from an invalid hour](previews/automations-configure.png)

**31–36 · Review and save.** At 800 × 620, Provider, Target and Permission start at y=445. Create stays at y=62 even after pasting twelve lines and scrolling the form. The VM connection explanation and action sit together at y=561. Changing the weekday time to 16:42 produced `42 16 * * 1-5`. Saving `0 30 * * 1-5` kept the expression, reported the invalid hour and left the draft editable. Focusing a field kept the error; editing cleared it.

![First visit, Manage and the same three runs in the selected automation's history, before and after](previews/automations-manage.png)

**37–42 · Start, edit or inspect.** Selecting *Fix failing CI* opens an unsaved draft with **Write worktree**. Cancel returns focus to that template. An empty Queued filter instead offers **Clear filters**. In compact Manage each definition now uses 84 pt rather than 65 pt. This costs a line, but exposes execution permission, the latest outcome and the next run together. Opening *Nightly dependency audit* history took one press instead of two and returned the same three runs.

![Wide Manage, Inbox and first visit showing the same three definitions, six runs and six templates](previews/automations-wide.png)

**43–45 · Use the wider pane.** Manage separates trigger and last activity once the execution line fits. Inbox adds provider and target beside the project. The two template groups move alongside each other. At intermediate widths the three-line Manage layout stays in use until **Write worktree** fits in the wider layout.

The [native preview scenes](../../apps/desktop/preview/capture.py) and [interaction tests](../../apps/desktop/src/tests/automations.rs) cover the main paths. Two issues surfaced only in replay: the last expanded row initially hid its session below the window, and focused text fields swallowed the editor shortcuts. The revised page reveals the expanded row and handles shortcuts before the field, while an open menu gets first use of Escape. Discoverability of the read dot and the history chevron still needs observation with users.

## Control audit

The [first implementation](https://github.com/caelurium/caelum/tree/20d49d97) makes the important information visible, but the visual weight of a control often has little to do with what it does. Seven gray boxes compete for attention in the editor, while **Retry** is styled like a timestamp. This is a design judgment. I captured 54 native states at both sizes in both themes, including pointer and keyboard interactions. The original 2× frames and element trees are separate from these crops.

Scores use the same 1–5 scale as above. Frequency and impact are estimates. Confidence is about the evidence in these fixtures, not measured user preference.

| Task | Frequency | Severity | Comprehension cost | Effort | Inconsistency | Confidence | Potential | Priority |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Choose a schedule and permission | 4 | 4 | 4 | 3 | 4 | 5 | 5 | P1 |
| Tell an action from a result | 5 | 4 | 4 | 3 | 4 | 5 | 5 | P1 |
| Recognise a filtered view | 5 | 3 | 4 | 3 | 4 | 5 | 4 | P1 |
| Run a definition or open its history | 3 | 4 | 4 | 3 | 3 | 4 | 4 | P2 |
| Read an unavailable action | 2 | 3 | 3 | 2 | 3 | 5 | 4 | P2 |

![46–52: weekday editor, compact menu, pointer and keyboard states, Create enabled and disabled, wide keyboard focus](previews/automations-controls-fields.png)

**46–47, 52 · Choose a schedule.** Each selector has a fill, an outline and a pair of arrows. The adjacent time field has just the outline. The 144 pt Repeat control opens a 200 × 350 pt menu at y=14, overlapping both the titlebar and part of Create. Keep the aligned columns and 34 pt targets. Compare a quiet filled surface with an outlined field, each with a single chevron. Test a menu sized to the choices. Success: every day is reachable, the menu clears the titlebar and the UTC time and permission still fit.

**48–49 · Move without committing.** Hovering Mondays paints a second shaded row under the checked Weekdays. Down after opening by mouse puts the keyboard ring on Weekdays. Preserve the check and keyboard navigation; try reserving the row fill for the current pointer or keyboard position. Success: distinguish the saved value from the next choice, choose Sundays with End and Return, or Escape back to Repeat without changing the draft.

**50–51 · Read Create.** The disabled control fades its whole surface to 40% opacity. In the captures its label-to-fill contrast falls to 2.55:1 in light and 3.29:1 in dark. Keep the fixed position, the connection action and the disabled semantics. Test muted ink on an opaque neutral surface. Aim for at least 4.5:1 in both previews with a clearly stronger enabled action.

![53–59: default and filtered Inbox, Run before and during hover, Archive, Restore and wide result actions](previews/automations-controls-actions.png)

**53–54, 59 · Identify the current filter.** An automation name replaces “All automations” in the same muted ink. The three 28 pt controls look like a line of captions. A user arriving from Manage could interpret the three visible runs as the whole Inbox. Compare individual outlined filters with quieter controls that emphasise only a restriction. Keep the existing row and direct history route. Success: a restricted value is identifiable after the pointer leaves, with room for the other two filters.

**55–56 · Start a run.** The history chevron, play triangle and ellipsis are three small marks in a row. Only the middle one starts work. The play target is 24 × 24 pt; its surface appears on hover. Compare a framed play glyph with a labelled Run button. Keep the name, next run, permission and history in place. Success: distinguish Run from history before hover, without another click or loss of the compact title.

**53, 57–59 · Act on a result.** Retry and Cancel use the same muted colour as the project and time. Restore looks like Back. Their alignment and one-press access are worth keeping. Try small labelled secondary buttons in the existing 74 pt action column. Success: preserve the six rows, two-line failure cause, keyboard focus and distinct Archive and Restore actions. Whether people recognise them faster needs observation with users.

## Comparing the controls

I built two versions in the desktop app and replayed the same 74 states in each, in light and dark at 800 × 620 and 1280 × 1000. Each pair below uses the same window, crop, data and interaction. The first two pairs isolate the selector surface. The others compare combinations of controls, so they support a visual choice rather than a claim about which individual change helps people work faster.

![60–69: two treatments for the weekday editor, target menu, history filter, Run and disabled Create](previews/automations-controls-comparison.png)

**60–63 · Set up a schedule.** A makes every dropdown easy to find, but the fills separate Repeat from the time it controls. I chose B's outline. Trigger, Repeat and Time read as one row. A single chevron distinguishes the two menus from the editable time. The same distinction works for Target beside the other execution fields.

**64–65 · Check the scope of a result.** A outlines every filter. In B the selected automation is the only filled value, even after the pointer leaves. I chose B for the filters and the inset Inbox/Manage switch. For repeated actions I preferred A's quiet fill: it gives Retry and Cancel a visible surface without adding a border to every row.

**66–67 · Run or inspect.** A's framed triangle takes 28 pt. B's **Run** takes 55 pt, but the verb separates starting work from following the history chevron. I kept the label and used the same fill as Retry. The longest fixture name, *Nightly dependency audit*, still fits at 800 pt.

**68–69 · Save a draft.** A still faded the label to 2.03:1 in light mode. The button applied opacity to the entire control after resolving its colours. I chose B's muted text on a solid neutral background and its outlined Cancel. The title supplies the context for **Create** and **Save**. Both occupy the same 76 × 32 pt slot, with the full action name and shortcut in the tooltip.

## Controls in the running app

![70–78: compact Repeat before and after, keyboard focus, custom schedule placement, disabled Create in both themes and wide Target](previews/automations-controls-menus.png)

**70–73 · Change a day.** The compact menu measures 144 × 277 pt and opens at y=87 in this draft. All ten choices fit. Weekdays keeps the check while the pointer or keyboard moves to Mondays. Escape returns focus to Repeat without changing the day. Return reopens the menu; End then Return selects Sundays.

**74–75 · Switch back from Custom cron.** A second pass caught a problem when reopening the menu. Moving the expression to its own line widened Repeat to 222 pt. In the editor for an existing schedule its menu covered both Cancel and Save. Keeping Repeat in the middle column leaves the expression the full width and both buttons visible. The menu starts at y=49, just below the 48 pt titlebar.

**76–78 · Check availability.** In the VM draft, Create now measures 5.37:1 in light mode and 7.17:1 in dark, sampled from the label and fill. The enabled button exceeds 17:1 in both. Disabled Create skips keyboard focus and has no hover response. In the wide editor the three execution controls stay 232 pt wide. The menu matches the field unless its choices need more space, up to 340 pt.

![79–85: Inbox before and after, keyboard focus on history, hover on Run, applied filters, Restore and wide Manage](previews/automations-controls-results.png)

**79–80 · Triage.** The first name stays at y=153 and the sixth row ends at y=573. The two-line checkout failure is still readable. Retry and Archive fit side by side in the same 74 pt column. The inset focus rings stay visible at the scroll area's edges, including on Cancel and Restore.

**81–85 · Inspect or act.** The latest activity opens history in one press. Adding Failed to *Nightly dependency audit* leaves one result, with both restrictions visible in the toolbar. In Archived, *Fix failing CI* has a labelled Restore in place of the back arrow. Run remains a separate action in both layouts. These are native fixture interactions; recognition and task time still need observation with users.
